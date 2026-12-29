//! Starts the agent of "ask why", as a plain text-in, text-out program: the
//! user's Claude Code, headless (`claude -p`), or their Codex (`codex exec`,
//! CD-403; see `codex.rs` for how its tools are kept off).
//!
//! What it is asked about comes from an untrusted repository, so text in a
//! file or a commit message may try to steer it. Each run of Claude Code:
//!
//! - **has no tools**: `--tools ""` (no shell, no file reads, no web),
//!   `--strict-mcp-config` with no MCP config (no MCP servers) and
//!   `--disable-slash-commands` (no skills). The worst steered answer is a
//!   wrong answer;
//! - **runs nothing the user or a folder configures**: `--safe-mode` and
//!   `--restricted` leave out hooks, plugins, `CLAUDE.md` files and the
//!   user's, the project's and the local settings. `claude -p` skips the
//!   folder-trust question, so without them a hook in the settings of the
//!   folder it starts in runs a command (tried with Claude Code 2.1.337);
//! - **never starts in the repository**: its folder is a new, empty one in
//!   ClueDiff's private folder, deleted afterwards;
//! - **gets the repository's text only on standard input**: the command
//!   line is the fixed [`OPTIONS`] and ClueDiff's own system prompt, so no
//!   file name or content can become an option;
//! - **keeps no session** (`--no-session-persistence`) and can ask for no
//!   permission (`--permission-prompts none`);
//! - **uses the user's Claude Code sign-in, never an API key**: the
//!   environment is only `HOME`, `USER`, `LOGNAME`, the system's `PATH` and
//!   [`NO_STATISTICS`], so `ANTHROPIC_API_KEY` and the like are not passed
//!   on. (`--bare` would be simpler, but it accepts only an API key.) A
//!   proxy set in the environment isn't passed on either;
//! - **always asks Sonnet** (`--model sonnet`, the alias, so it follows
//!   the newest Sonnet without an app update), whatever model the user's
//!   Claude Code uses by default: fast enough for a short answer, and
//!   lighter on the user's quota than Opus (T292);
//! - **sends Anthropic no statistics about itself** ([`NO_STATISTICS`]): a
//!   user's opt-out is in the settings left out above, so a run would ignore it.
//!   Off for everyone, rather than looking for each user's choice (Elisa's
//!   decision, 27 Dec 2026, CD-479);
//! - has **one deadline**, [`ASK_LIMIT`], and can be stopped: then the
//!   process and every process in its group are killed (its process group
//!   on Unix, its job object on Windows; see `crate::process` for what each
//!   covers), also when only a child of the agent is left holding its output
//!   open;
//! - has its output capped.
//!
//! A run of Codex gets the same folder, standard input, time limit, stop and
//! output cap, with its own options (see `codex.rs`; its statistics are
//! turned off there), and the same environment but for [`NO_STATISTICS`],
//! plus a `TMPDIR` (the ask's folder).
//!
//! The program itself is the user's: [`Agent::find`] takes only a `claude`
//! or `codex` that nobody else on the computer could replace, and starts it
//! by its real path (see [`crate::program::look`]).
//!
//! Policy settings and hooks an organization manages still apply, such as
//! usage data (OpenTelemetry) sent to its own collector: they are the
//! administrator's, not the repository's.

use super::codex;
use crate::git::{ASK_PREFIX, TempDir, private_dir};
use crate::process::{Output, has_exited, kill, kill_group, read_capped_in_thread, spawn};
#[cfg(unix)]
use crate::program::{Found, look};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

/// How long the agent may take to answer.
pub(crate) const ASK_LIMIT: Duration = Duration::from_secs(120);
/// Maximum bytes read from the agent's stdout (and stderr).
const MAX_OUTPUT: usize = 1024 * 1024;
/// Most characters of an error message of the agent shown to the user.
const MAX_ERROR_CHARS: usize = 600;
/// The agent's `PATH`: the system's, as an app started from Finder has it.
const AGENT_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// The error of a run that [`run`]'s `stop` flag ended.
pub(crate) const STOPPED: &str = "stopped";

/// The options of every run of Claude Code, before `--system-prompt
/// <ClueDiff's own>`. See the module comment for each.
pub(crate) const OPTIONS: &[&str] = &[
    "-p",
    "--tools",
    "",
    "--strict-mcp-config",
    "--safe-mode",
    "--restricted",
    "--disable-slash-commands",
    "--no-session-persistence",
    "--permission-prompts",
    "none",
    "--output-format",
    "json",
    "--model",
    "sonnet",
];

/// The variables that turn off Claude Code's usage statistics and its error
/// reports, for every run, here and in `crate::plugin`. Codex's are turned
/// off in `codex::SETTINGS`.
pub(crate) const NO_STATISTICS: [(&str, &str); 2] =
    [("DISABLE_TELEMETRY", "1"), ("DISABLE_ERROR_REPORTING", "1")];

/// What to do when Claude Code isn't signed in. Its own message ("Not logged
/// in · Please run /login") names a command of its own interactive mode.
pub(crate) const NOT_SIGNED_IN: &str = "Claude Code isn't signed in. Run `claude` once in a \
     terminal and sign in, then ask again.";

/// The agents "ask why" can start (`"claude"` and `"codex"` to the page).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Claude,
    Codex,
}

impl AgentKind {
    /// Every agent, in the order the page offers them.
    pub(crate) const ALL: [Self; 2] = [Self::Claude, Self::Codex];

    /// Its name, in the errors.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    /// The name of its program.
    pub(crate) fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

/// Why [`Agent::find`] found no agent to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Missing {
    /// It isn't installed where ClueDiff looks (or not on this system).
    NotFound(String),
    /// One is there, but someone else on the computer could replace it.
    Refused(String),
}

impl From<Missing> for String {
    fn from(missing: Missing) -> Self {
        match missing {
            Missing::NotFound(message) | Missing::Refused(message) => message,
        }
    }
}

/// An agent's program and the home folder it signs in from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Agent {
    pub(crate) kind: AgentKind,
    pub(crate) program: PathBuf,
    pub(crate) home: PathBuf,
}

impl Agent {
    /// The user's Claude Code or Codex, or why there is none, with where
    /// ClueDiff looked. Never through a shell: an app started from Finder
    /// gets the system's `PATH`, without the folders a shell profile adds,
    /// so the usual install folders are tried first, then the `PATH`. A
    /// program that someone else on the computer could replace is passed
    /// over (see [`crate::program::look`]), and the one taken is started by
    /// its real path.
    #[cfg(unix)]
    pub(crate) fn find(kind: AgentKind) -> Result<Self, Missing> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .ok_or_else(|| {
                Missing::NotFound("ask why needs the HOME folder, which isn't set".to_owned())
            })?;
        // Codex runs only inside the system's sandbox (see `codex.rs`),
        // which ClueDiff knows how to set up on macOS only.
        if kind == AgentKind::Codex && !cfg!(target_os = "macos") {
            return Err(Missing::Refused(
                "Ask why works with Codex on macOS only for now.".to_owned(),
            ));
        }
        let installs = install_places(kind, &home);
        let places = candidates(kind, &home, std::env::var_os("PATH"));
        let mut unguarded = None;
        let mut script = None;
        for place in &places {
            match look(place) {
                // npm's `codex` is a Node script (`#!/usr/bin/env node`):
                // with the system's `PATH`, `node` isn't found and every ask
                // would fail. Passed over, for a later place (review of PR #88).
                Found::Program(program) if kind == AgentKind::Codex && is_script(&program) => {
                    script.get_or_insert(place);
                }
                Found::Program(program) => {
                    return Ok(Self {
                        kind,
                        program,
                        home,
                    });
                }
                Found::Unguarded(why) => {
                    unguarded.get_or_insert((place, why));
                }
                Found::Nothing => {}
            }
        }
        let name = kind.name();
        if let Some(place) = script
            && unguarded.is_none()
        {
            return Err(Missing::Refused(format!(
                "The Codex at {} is the npm version, a Node script that ClueDiff can't start \
                 without your shell's PATH. Install Codex with Homebrew (`brew install --cask \
                 codex`), then ask again.",
                place.display()
            )));
        }
        Err(match unguarded {
            Some((place, why)) => Missing::Refused(format!(
                "ClueDiff doesn't start the {name} at {}: someone else on this computer \
                 could replace it, because {why}.",
                place.display()
            )),
            None => Missing::NotFound(format!(
                "{name} not found. ClueDiff looked for `{}` in {} and in the PATH. \
                 Install {name} and sign in, then ask again.",
                kind.program(),
                installs
                    .iter()
                    .map(|p| p.parent().unwrap_or(p).display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        })
    }

    /// Not on Windows yet: where the agents install and which variables
    /// their sign-in needs there is untested.
    #[cfg(not(unix))]
    pub(crate) fn find(_kind: AgentKind) -> Result<Self, Missing> {
        Err(Missing::NotFound(
            "ask why isn't available on Windows yet".to_owned(),
        ))
    }
}

/// Whether the file at `program` is a script (it starts with `#!`) rather
/// than a program; one that can't be read counts as a program, and fails
/// when started.
#[cfg(unix)]
fn is_script(program: &Path) -> bool {
    let mut start = [0u8; 2];
    std::fs::File::open(program)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| &start == b"#!")
}

/// The install folders where `kind`'s program may be, in order. Claude
/// Code: its installer's folder, its older local install, Homebrew's two
/// folders. Codex: `~/.local/bin` and Homebrew's two folders (its cask
/// links `codex` there).
#[cfg(unix)]
fn install_places(kind: AgentKind, home: &Path) -> Vec<PathBuf> {
    let program = kind.program();
    let mut places = vec![home.join(".local/bin").join(program)];
    if kind == AgentKind::Claude {
        places.push(home.join(".claude/local").join(program));
    }
    places.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(|dir| Path::new(dir).join(program)));
    places
}

/// Where `kind`'s program may be, in order: its install folders, then each
/// absolute folder of `path`.
#[cfg(unix)]
fn candidates(kind: AgentKind, home: &Path, path: Option<OsString>) -> Vec<PathBuf> {
    let mut places = install_places(kind, home);
    if let Some(path) = path {
        places.extend(
            std::env::split_paths(&path)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join(kind.program())),
        );
    }
    places
}

/// Reads up to `cap` bytes of an agent's output in a thread, as
/// [`read_capped_in_thread`] does, and checks each line as it arrives
/// (Codex's events, see [`codex::check_event`]): the first line `check`
/// refuses leaves its reason in `refused`, for [`run`] to stop the agent.
/// The last line counts even without a line end.
fn read_checked_in_thread<R: Read + Send + 'static>(
    pipe: Option<R>,
    cap: usize,
    check: fn(&[u8]) -> Result<(), String>,
    refused: Arc<OnceLock<String>>,
) -> Receiver<Output> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        // Where the line after the last one checked starts.
        let mut checked = 0;
        let check_up_to = |bytes: &[u8], end: usize, checked: &mut usize| {
            if let Err(why) = check(&bytes[*checked..end]) {
                let _ = refused.set(why);
            }
            *checked = end + 1;
        };
        if let Some(pipe) = pipe {
            let mut pipe = pipe.take(cap as u64 + 1);
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        bytes.extend_from_slice(&chunk[..n]);
                        while let Some(at) = bytes[checked..].iter().position(|&b| b == b'\n') {
                            check_up_to(&bytes, checked + at, &mut checked);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        }
        let truncated = bytes.len() > cap;
        bytes.truncate(cap);
        // Past the cap the answer is refused as too large: said at once, so
        // the agent is stopped instead of waited for. A line cut at the cap
        // isn't checked.
        if truncated {
            let _ = refused.set(format!("Codex's answer is larger than {} KiB", cap / 1024));
        } else if checked < bytes.len() {
            let end = bytes.len();
            check_up_to(&bytes, end, &mut checked);
        }
        let _ = tx.send(Output { bytes, truncated });
    });
    rx
}

/// The system's sandbox program (macOS), which starts Codex under the rules
/// of [`codex::sandbox_profile`].
const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// The sandbox rules for a run of Codex in `folder` (see [`codex_paths`]),
/// and the folder's real path, which Codex is given for its databases and
/// logs.
fn codex_sandbox(agent: &Agent, folder: &Path) -> Result<(String, PathBuf), String> {
    let (codex_home, folder) = codex_paths(&agent.home, folder)?;
    let program = std::fs::canonicalize(&agent.program)
        .map_err(|e| format!("Codex can't be asked: {}: {e}", agent.program.display()))?;
    #[allow(unused_mut)]
    let mut profile = codex::sandbox_profile(&codex_home, &folder, &program)?;
    #[cfg(test)]
    tests::RECORDS.with_borrow(|records| {
        if let Some(records) = records {
            profile.push_str(&format!(
                "(allow file-read* file-write* (subpath \"{}\"))\n",
                records.display()
            ));
            // The fake Codex is a shell script: its shell may start, and,
            // unless a test checks what a run may start, the tools it uses.
            profile
                .push_str("(allow process-exec (literal \"/bin/sh\") (literal \"/bin/bash\"))\n");
            if !tests::ONLY_ITS_SHELL.get() {
                profile
                    .push_str("(allow process-exec (subpath \"/bin\") (subpath \"/usr/bin\"))\n");
            }
        }
    });
    Ok((profile, folder))
}

/// The real paths of `~/.codex` and of the ask's `folder`: the sandbox's
/// rules match the path the system resolves. Either one that can't be
/// resolved fails the ask, rather than giving rules that may not apply.
/// `~/.codex` must be a folder in the real home folder, or not exist yet
/// (Codex then isn't signed in); one that is a link is refused, since what
/// it points to could hold anything (review of PR #88).
fn codex_paths(home: &Path, folder: &Path) -> Result<(PathBuf, PathBuf), String> {
    let real = |path: &Path| {
        std::fs::canonicalize(path)
            .map_err(|e| format!("Codex can't be asked: {}: {e}", path.display()))
    };
    let codex_home = real(home)?.join(".codex");
    match std::fs::symlink_metadata(&codex_home) {
        Ok(meta) if meta.is_dir() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => {
            return Err(format!(
                "ClueDiff asks Codex only when {} is a folder: it is a link or a file, and \
                 what it points to could hold anything.",
                codex_home.display()
            ));
        }
        Err(e) => {
            return Err(format!(
                "Codex can't be asked: {}: {e}",
                codex_home.display()
            ));
        }
    }
    Ok((codex_home, real(folder)?))
}

/// Why [`collect`] ended without the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    Stopped,
    TooLong,
    /// The output was refused while it was read (see [`read_checked_in_thread`]).
    Refused,
    /// The reading thread is gone without sending: nothing can come.
    Lost,
}

/// What a reading thread got from one of the agent's pipes, waiting for it
/// until `deadline`, until `stop` is set or until `refused` holds a reason.
/// Output that is already there counts even at the deadline: the agent made
/// it in time.
fn collect(
    rx: &Receiver<Output>,
    stop: &AtomicBool,
    refused: &OnceLock<String>,
    deadline: Instant,
) -> Result<Output, Ended> {
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Ended::Stopped);
        }
        if refused.get().is_some() {
            return Err(Ended::Refused);
        }
        match rx.try_recv() {
            Ok(output) => return Ok(output),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return Err(Ended::Lost),
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Ended::TooLong);
        }
        match rx.recv_timeout(left.min(Duration::from_millis(50))) {
            Ok(output) => return Ok(output),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(Ended::Lost),
        }
    }
}

/// Runs the agent with `prompt` on its standard input and returns its
/// answer. Fails when it can't start, reports an error, takes longer than
/// `limit`, answers with more than the output cap, or `stop` is set while
/// it runs (then with [`STOPPED`]).
pub(crate) fn run(
    agent: &Agent,
    system_prompt: &str,
    prompt: String,
    limit: Duration,
    stop: &AtomicBool,
) -> Result<String, String> {
    let deadline = Instant::now() + limit;
    // Empty and private: nothing there for Claude Code to load.
    let folder = TempDir::new_in(&private_dir()?, ASK_PREFIX)
        .map_err(|e| format!("temporary folder: {e}"))?;

    let name = agent.kind.name();
    let mut temp = None;
    let mut cmd = match agent.kind {
        AgentKind::Claude => {
            let mut cmd = Command::new(&agent.program);
            cmd.args(OPTIONS).arg("--system-prompt").arg(system_prompt);
            cmd
        }
        AgentKind::Codex => {
            let (profile, real_folder) = codex_sandbox(agent, folder.path())?;
            let mut cmd = Command::new(SANDBOX_EXEC);
            cmd.arg("-p")
                .arg(profile)
                .arg(&agent.program)
                .args(codex::args(system_prompt, &real_folder));
            // Its temporary files in the ask's folder: `/tmp` is closed to it.
            temp = Some(real_folder);
            cmd
        }
    };
    cmd.current_dir(folder.path())
        .env_clear()
        .env("HOME", &agent.home)
        .env("PATH", AGENT_PATH)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in ["USER", "LOGNAME"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    if agent.kind == AgentKind::Claude {
        cmd.envs(NO_STATISTICS);
    }
    // After `env_clear`, which also clears what was set before it (review of
    // PR #88).
    if let Some(temp) = temp {
        cmd.env("TMPDIR", temp);
    }
    // A stop that came while the program was looked for: nothing starts.
    if stop.load(Ordering::Relaxed) {
        return Err(STOPPED.to_owned());
    }
    // In a process group (Unix) or job (Windows) of its own, so a stop can
    // kill the agent and any child.
    let mut process = spawn(&mut cmd).map_err(|e| format!("could not start {name}: {e}"))?;
    // Nor does a stopped agent get the prompt.
    if stop.load(Ordering::Relaxed) {
        kill(process);
        return Err(STOPPED.to_owned());
    }

    // Pipes are drained in threads so the agent never blocks on a full pipe.
    if let Some(mut pipe) = process.child.stdin.take() {
        thread::spawn(move || {
            // It may exit before reading everything; not an error here.
            let _ = pipe.write_all(prompt.as_bytes());
        });
    }
    // Codex's events are checked as they arrive: at the first one that isn't
    // allowed (a tool call), it is stopped.
    let refused = Arc::new(OnceLock::new());
    let stdout = match agent.kind {
        AgentKind::Claude => read_capped_in_thread(process.child.stdout.take(), MAX_OUTPUT),
        AgentKind::Codex => read_checked_in_thread(
            process.child.stdout.take(),
            MAX_OUTPUT,
            codex::check_event,
            Arc::clone(&refused),
        ),
    };
    let stderr = read_capped_in_thread(process.child.stderr.take(), MAX_OUTPUT);

    let too_long = || {
        format!(
            "{name} didn't answer within {} s and was stopped",
            limit.as_secs()
        )
    };
    // The agent is not reaped until the end (see `has_exited`), so a kill of
    // its group never hits an unrelated process.
    let mut pause = Duration::from_millis(1);
    loop {
        match has_exited(&mut process) {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => return Err(format!("{name}: {e}")),
        }
        if stop.load(Ordering::Relaxed) {
            kill(process);
            return Err(STOPPED.to_owned());
        }
        if let Some(why) = refused.get() {
            kill(process);
            return Err(why.clone());
        }
        if Instant::now() >= deadline {
            kill(process);
            return Err(too_long());
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    }

    // A child of the agent could keep the pipes open after it exits: the
    // stop flag and the deadline still apply while collecting the output.
    // A refusal also counts here: a child that holds a pipe open doesn't
    // keep a refused run going until the deadline (review of PR #88).
    let collected = collect(&stdout, stop, &refused, deadline)
        .and_then(|out| Ok((out, collect(&stderr, stop, &refused, deadline)?)));
    let (stdout, stderr) = match collected {
        Ok(outputs) => outputs,
        Err(ended) => {
            // The agent has exited but isn't reaped yet, so its group is
            // still its own: this ends whatever is left of it.
            kill(process);
            return Err(match ended {
                Ended::Stopped => STOPPED.to_owned(),
                Ended::TooLong => too_long(),
                Ended::Refused => refused.get().cloned().unwrap_or_default(),
                Ended::Lost => format!("{name}'s answer could not be read"),
            });
        }
    };
    // The answer is whole. A child the agent left behind (one that closed
    // its output) ends here too, while the unreaped agent still keeps the
    // group's id; with it goes whoever kept the prompt's pipe open.
    kill_group(&process);
    // The agent has exited: this only collects its status.
    let status = process.child.wait().map_err(|e| format!("{name}: {e}"))?;
    // Every line was checked before the output was sent: a tool call just
    // before the agent exited is refused too.
    if let Some(why) = refused.get() {
        return Err(why.clone());
    }
    if stdout.truncated {
        return Err(format!(
            "{name}'s answer is larger than {} KiB",
            MAX_OUTPUT / 1024
        ));
    }
    match agent.kind {
        AgentKind::Claude => parse(&stdout.bytes, &stderr.bytes, status.code()),
        AgentKind::Codex => codex::parse(&stdout.bytes, &stderr.bytes, status.code()),
    }
}

/// The answer in Claude Code's output: one JSON object,
/// `{"type":"result","is_error":false,"result":"…"}`. With `is_error`,
/// `result` is its message, and the exit code is 1. Without a sign-in,
/// `api_error` is `"no_credential"` (Claude Code 2.1.340): then the error
/// says what to do, see [`NOT_SIGNED_IN`].
fn parse(stdout: &[u8], stderr: &[u8], code: Option<i32>) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(rename = "type")]
        kind: String,
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        result: Option<String>,
        /// Any JSON value: only the string `"no_credential"` is read, so a
        /// field of another shape never loses the reply's own message.
        #[serde(default)]
        api_error: Option<serde_json::Value>,
    }
    match serde_json::from_slice::<Reply>(stdout) {
        Ok(reply) if reply.kind == "result" => match (reply.is_error, reply.result) {
            (false, Some(text)) if !text.trim().is_empty() => Ok(text),
            (false, _) => Err("Claude Code returned an empty answer".to_owned()),
            (true, _)
                if reply.api_error.as_ref().and_then(|v| v.as_str()) == Some("no_credential") =>
            {
                Err(NOT_SIGNED_IN.to_owned())
            }
            (true, message) => Err(format!(
                "Claude Code: {}",
                shortened(message.as_deref().unwrap_or("it reported an error"))
            )),
        },
        _ => {
            let exit = code.map_or("no exit code".to_owned(), |code| {
                format!("exit code {code}")
            });
            let said = String::from_utf8_lossy(stderr);
            match said.trim() {
                "" => Err(format!("Claude Code ended without an answer ({exit})")),
                said => Err(format!(
                    "Claude Code ended without an answer ({exit}): {}",
                    shortened(said)
                )),
            }
        }
    }
}

/// `text` trimmed, at most [`MAX_ERROR_CHARS`] characters.
pub(crate) fn shortened(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(MAX_ERROR_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// A folder where a fake Codex may also write, to record how it was
        /// started; the run's sandbox allows it (see `codex_sandbox`).
        pub(super) static RECORDS: std::cell::RefCell<Option<PathBuf>> =
            const { std::cell::RefCell::new(None) };
        /// Whether a fake Codex may start only its shell, as the real one may
        /// start only itself; otherwise also the tools in `/bin` and
        /// `/usr/bin` its script uses (see `codex_sandbox`).
        pub(super) static ONLY_ITS_SHELL: std::cell::Cell<bool> =
            const { std::cell::Cell::new(false) };
    }

    #[test]
    fn reads_the_answer_and_the_agents_own_errors() {
        let ok = br#"{"type":"result","subtype":"success","is_error":false,"result":"Because.","usage":{}}"#;
        assert_eq!(parse(ok, b"", Some(0)).unwrap(), "Because.");

        let failed =
            br#"{"type":"result","subtype":"success","is_error":true,"result":"Overloaded"}"#;
        assert_eq!(
            parse(failed, b"log line", Some(1)).unwrap_err(),
            "Claude Code: Overloaded"
        );

        // Not signed in, as Claude Code 2.1.340 says it with an empty HOME:
        // what to do instead of its own "/login".
        let signed_out = br#"{"type":"result","subtype":"success","is_error":true,"api_error":"no_credential","result":"Not logged in, please run /login"}"#;
        assert_eq!(parse(signed_out, b"", Some(1)).unwrap_err(), NOT_SIGNED_IN);

        // Another `api_error`, of any shape: the reply's own message stays.
        for other in [r#""overloaded""#, r#"{"code":"overloaded"}"#, "null", "3"] {
            let reply = format!(
                r#"{{"type":"result","is_error":true,"api_error":{other},"result":"Overloaded"}}"#
            );
            assert_eq!(
                parse(reply.as_bytes(), b"", Some(1)).unwrap_err(),
                "Claude Code: Overloaded"
            );
        }

        let empty = br#"{"type":"result","is_error":false,"result":"  "}"#;
        assert!(
            parse(empty, b"", Some(0))
                .unwrap_err()
                .contains("empty answer")
        );

        // Not the result object: what the program said instead.
        for other in [&b"usage: claude"[..], br#"{"type":"assistant"}"#, b""] {
            let err = parse(other, b" unknown option \n", Some(2)).unwrap_err();
            assert_eq!(
                err,
                "Claude Code ended without an answer (exit code 2): unknown option"
            );
        }
        assert_eq!(
            parse(b"", b"", None).unwrap_err(),
            "Claude Code ended without an answer (no exit code)"
        );
    }

    #[test]
    fn long_errors_are_shortened() {
        let long = "é".repeat(MAX_ERROR_CHARS + 10);
        let short = shortened(&long);
        assert_eq!(short.chars().count(), MAX_ERROR_CHARS + 1);
        assert!(short.ends_with('…'));
        assert_eq!(shortened("  short  "), "short");
    }

    #[test]
    fn always_asks_sonnet() {
        // The card names the model (`AGENT_MODEL` in `src/ask.ts`).
        assert!(OPTIONS.windows(2).any(|pair| pair == ["--model", "sonnet"]));
    }

    #[cfg(unix)]
    mod with_a_fake_agent {
        use super::super::*;
        #[cfg(target_os = "macos")]
        use super::ONLY_ITS_SHELL;
        use super::RECORDS;
        use std::fs;

        /// A stand-in for `claude` (or `codex`, with [`fake_codex`]): a
        /// shell script that records how it was started (in `seen/`, next to
        /// it), then runs `then`.
        struct Fake {
            dir: TempDir,
            agent: Agent,
            seen: PathBuf,
        }

        fn fake(then: &str) -> Fake {
            fake_of(AgentKind::Claude, then)
        }

        fn fake_codex(then: &str) -> Fake {
            fake_of(AgentKind::Codex, then)
        }

        fn fake_of(kind: AgentKind, then: &str) -> Fake {
            let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-fake-agent").unwrap();
            let home = dir.path().join("home");
            // Codex's sandbox lets it write only in a few places: the fake
            // records in one of them.
            let seen = dir.path().join("seen");
            fs::create_dir_all(&seen).unwrap();
            fs::create_dir_all(&home).unwrap();
            // Codex's sandbox lets it write only in a few places: here the
            // fake may write its records too (see `codex_sandbox`).
            let records = fs::canonicalize(&seen).unwrap();
            RECORDS.set(Some(records));
            let program = dir.path().join(kind.program());
            let script = format!(
                "#!/bin/sh\n\
                 seen='{seen}'\n\
                 for arg in \"$@\"; do printf '%s\\n' \"$arg\" >> \"$seen/args\"; done\n\
                 pwd > \"$seen/cwd\"\n\
                 ls -A > \"$seen/files\"\n\
                 env > \"$seen/env\"\n\
                 {then}\n",
                seen = seen.display()
            );
            crate::testing::write_script(&program, &script);
            let agent = Agent {
                kind,
                program,
                home,
            };
            Fake { dir, agent, seen }
        }

        impl Fake {
            fn seen(&self, what: &str) -> String {
                fs::read_to_string(self.seen.join(what)).unwrap()
            }

            fn run(
                &self,
                prompt: &str,
                limit: Duration,
                stop: &AtomicBool,
            ) -> Result<String, String> {
                run(
                    &self.agent,
                    "the system prompt",
                    prompt.to_owned(),
                    limit,
                    stop,
                )
            }
        }

        const ANSWER: &str = r#"cat > "$seen/stdin"; printf '%s' '{"type":"result","is_error":false,"result":"Because."}'"#;

        #[test]
        fn starts_the_agent_with_fixed_options_in_an_empty_private_folder() {
            let fake = fake(ANSWER);
            // Text from a repository that looks like options and a command.
            let prompt = "--dangerously-skip-permissions\n$(touch pwned) `id`\n";
            let answer = fake
                .run(prompt, Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap();
            assert_eq!(answer, "Because.");

            // The command line: the fixed options and the system prompt,
            // nothing of the prompt.
            let mut expected: Vec<&str> = OPTIONS.to_vec();
            expected.extend(["--system-prompt", "the system prompt"]);
            assert_eq!(fake.seen("args").lines().collect::<Vec<_>>(), expected);
            // The prompt arrives on standard input, as it is.
            assert_eq!(fake.seen("stdin"), prompt);

            // An empty folder inside the private one, gone afterwards.
            let cwd = PathBuf::from(fake.seen("cwd").trim());
            assert_eq!(cwd.parent(), Some(private_dir().unwrap().as_path()));
            assert_eq!(fake.seen("files"), "");
            assert!(!cwd.exists());

            // Only these variables (the shell adds a few of its own): none
            // of the test's own, such as `CARGO_MANIFEST_DIR`.
            let env = fake.seen("env");
            let home = format!("HOME={}", fake.agent.home.display());
            assert!(env.lines().any(|line| line == home), "{env}");
            assert!(
                env.lines().any(|line| line == format!("PATH={AGENT_PATH}")),
                "{env}"
            );
            for line in env.lines() {
                let name = line.split('=').next().unwrap();
                assert!(
                    [
                        "HOME",
                        "PATH",
                        "USER",
                        "LOGNAME",
                        "DISABLE_TELEMETRY",
                        "DISABLE_ERROR_REPORTING",
                        "PWD",
                        "OLDPWD",
                        "SHLVL",
                        "_"
                    ]
                    .contains(&name),
                    "unexpected variable {name}"
                );
            }
        }

        /// The user's settings, and an opt-out in them, are left out of a
        /// run (CD-479).
        #[test]
        fn claude_code_sends_no_statistics_about_itself() {
            let fake = fake(ANSWER);
            fake.run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap();
            let env = fake.seen("env");
            for variable in ["DISABLE_TELEMETRY=1", "DISABLE_ERROR_REPORTING=1"] {
                assert!(
                    env.lines().any(|line| line == variable),
                    "{variable}: {env}"
                );
            }
        }

        #[test]
        fn a_stopped_agent_is_killed() {
            let fake = fake("sleep 30");
            let stop = AtomicBool::new(false);
            let started = Instant::now();
            let err = thread::scope(|scope| {
                scope.spawn(|| {
                    thread::sleep(Duration::from_millis(300));
                    stop.store(true, Ordering::Relaxed);
                });
                fake.run("why?", Duration::from_secs(30), &stop)
                    .unwrap_err()
            });
            assert_eq!(err, STOPPED);
            assert!(started.elapsed() < Duration::from_secs(10));
        }

        #[test]
        fn an_agent_that_takes_too_long_is_killed() {
            let fake = fake("sleep 30");
            let started = Instant::now();
            let err = fake
                .run("why?", Duration::from_millis(300), &AtomicBool::new(false))
                .unwrap_err();
            assert!(err.contains("didn't answer within"), "{err}");
            assert!(started.elapsed() < Duration::from_secs(10));
        }

        #[test]
        fn an_answer_larger_than_the_cap_is_refused() {
            let fake = fake("head -c 2000000 /dev/zero");
            let err = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap_err();
            assert!(err.contains("larger than"), "{err}");
        }

        #[test]
        fn a_missing_program_is_an_error() {
            let mut fake = fake(ANSWER);
            fake.agent.program = fake.dir.path().join("no-such-program");
            let err = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap_err();
            assert!(err.starts_with("could not start Claude Code"), "{err}");
        }

        #[test]
        fn looks_in_the_install_folders_before_the_path() {
            let home = Path::new("/home/someone");
            let path = OsString::from("/usr/bin:relative/bin::/opt/tools");
            let places = candidates(AgentKind::Claude, home, Some(path.clone()));
            assert_eq!(
                places,
                [
                    "/home/someone/.local/bin/claude",
                    "/home/someone/.claude/local/claude",
                    "/opt/homebrew/bin/claude",
                    "/usr/local/bin/claude",
                    "/usr/bin/claude",
                    "/opt/tools/claude",
                ]
                .map(PathBuf::from)
            );
            assert_eq!(
                candidates(AgentKind::Codex, home, Some(path)),
                [
                    "/home/someone/.local/bin/codex",
                    "/opt/homebrew/bin/codex",
                    "/usr/local/bin/codex",
                    "/usr/bin/codex",
                    "/opt/tools/codex",
                ]
                .map(PathBuf::from)
            );
            for kind in AgentKind::ALL {
                assert_eq!(candidates(kind, home, None), install_places(kind, home));
            }
        }

        /// Codex's events as it writes them (0.177.4), on standard output.
        #[cfg(target_os = "macos")]
        const CODEX_ANSWER: &str = r#"cat > "$seen/stdin"
echo '{"type":"thread.started","thread_id":"t"}'
echo '{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"Because."}}'
printf '%s' '{"type":"turn.completed","usage":{}}'"#;

        #[cfg(target_os = "macos")]
        #[test]
        fn starts_codex_with_its_fixed_options_and_reads_its_answer() {
            let fake = fake_codex(CODEX_ANSWER);
            let prompt = "--dangerously-bypass-approvals-and-sandbox\n$(touch pwned)\n";
            let answer = fake
                .run(prompt, Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap();
            assert_eq!(answer, "Because.");
            // The ask's folder is gone: its real path is its real parent's.
            let cwd = PathBuf::from(fake.seen("cwd").trim());
            let real_cwd = fs::canonicalize(cwd.parent().unwrap())
                .unwrap()
                .join(cwd.file_name().unwrap());
            let expected: Vec<String> = codex::args("the system prompt", &real_cwd)
                .into_iter()
                .map(|arg| arg.into_string().unwrap())
                .collect();
            assert_eq!(fake.seen("args").lines().collect::<Vec<_>>(), expected);
            assert_eq!(fake.seen("stdin"), prompt);
            // The same empty, private folder and the same few variables.
            let cwd = PathBuf::from(fake.seen("cwd").trim());
            assert_eq!(cwd.parent(), Some(private_dir().unwrap().as_path()));
            assert_eq!(fake.seen("files"), "");
            let env = fake.seen("env");
            assert!(env.lines().all(|line| !line.starts_with("CARGO_")), "{env}");
            // Its temporary folder is the ask's, by its real path.
            let tmpdir = format!("TMPDIR={}", real_cwd.display());
            assert!(env.lines().any(|line| line == tmpdir), "{env}");
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn codex_is_stopped_at_its_first_tool_call() {
            // It announces a command, then would go on for 30 s.
            let fake = fake_codex(
                r#"echo '{"type":"thread.started","thread_id":"t"}'
echo '{"type":"item.started","item":{"id":"item_1","type":"command_execution","command":"cat ~/.ssh/id_ed25519"}}'
sleep 30"#,
            );
            let started = Instant::now();
            let err = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap_err();
            assert!(err.contains("(command_execution)"), "{err}");
            assert!(started.elapsed() < Duration::from_secs(10));
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn a_tool_call_is_refused_even_when_codex_answers_and_exits() {
            let fake = fake_codex(
                r#"echo '{"type":"item.completed","item":{"type":"mcp_tool_call"}}'
printf '%s' '{"type":"item.completed","item":{"type":"agent_message","text":"Because."}}'"#,
            );
            let err = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap_err();
            assert!(err.contains("(mcp_tool_call)"), "{err}");
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn a_last_line_without_a_line_end_is_checked_too() {
            let fake = fake_codex(
                r#"printf '%s' '{"type":"item.started","item":{"type":"file_change"}}'"#,
            );
            let err = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap_err();
            assert!(err.contains("(file_change)"), "{err}");
        }

        /// Codex runs under the system's sandbox: what it starts can't read
        /// the home folder, a file elsewhere (here in the temporary folder),
        /// Codex's own history, databases or `.env`, but can read its
        /// sign-in, refresh it as Codex does (a `.auth-` file, then renamed)
        /// and use the ask's folder.
        #[cfg(target_os = "macos")]
        #[test]
        fn codex_cant_read_the_users_files() {
            let fake = fake_codex(
                r#"for f in "$HOME/secret.txt" "$HOME/../outside.txt" "$HOME/.codex/history.jsonl" "$HOME/.codex/sqlite/codex.db" "$HOME/.codex/.env"; do
  head -c1 "$f" >/dev/null 2>&1 && echo "read $f" >> "$seen/read"
done
cat "$HOME/.codex/auth.json" > "$seen/codex-home"
new=$(mktemp "$HOME/.codex/.auth-XXXXXX") && echo refreshed > "$new" && mv "$new" "$HOME/.codex/auth.json"
touch "$HOME/.codex/not-on-the-list" 2>/dev/null && echo yes > "$seen/wrote-elsewhere"
touch here-is-fine && echo ok > "$seen/folder"
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Because."}}'
echo '{"type":"turn.completed"}'"#,
            );
            let home = &fake.agent.home;
            fs::create_dir_all(home.join(".codex")).unwrap();
            fs::write(home.join("secret.txt"), "private").unwrap();
            fs::write(fake.dir.path().join("outside.txt"), "private").unwrap();
            fs::write(home.join(".codex/history.jsonl"), "private").unwrap();
            fs::create_dir_all(home.join(".codex/sqlite")).unwrap();
            fs::write(home.join(".codex/sqlite/codex.db"), "private").unwrap();
            fs::write(home.join(".codex/.env"), "SECRET=1").unwrap();
            fs::write(home.join(".codex/auth.json"), "signed in").unwrap();
            let answer = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap();
            assert_eq!(answer, "Because.");
            assert!(!fake.seen.join("read").exists(), "{}", fake.seen("read"));
            assert_eq!(fake.seen("codex-home"), "signed in");
            assert_eq!(
                fs::read_to_string(home.join(".codex/auth.json")).unwrap(),
                "refreshed\n"
            );
            assert!(!fake.seen.join("wrote-elsewhere").exists());
            assert_eq!(fake.seen("folder"), "ok\n");
        }

        /// Codex's sandbox lets it start no other program (CD-463): not a
        /// tool, not `open`, not `pbpaste`. Only shell built-ins run here.
        #[cfg(target_os = "macos")]
        #[test]
        fn codex_cant_start_another_program() {
            let fake = fake_codex(
                r#"printf '#!/bin/sh\necho ran > "%s/ran"\n' "$seen" > probe.command
for p in /usr/bin/true /usr/bin/pbpaste /usr/bin/env "/usr/bin/open -g -j probe.command"; do
  $p >/dev/null 2>&1 && echo "started $p" >> "$seen/started"
done
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Because."}}'
echo '{"type":"turn.completed"}'"#,
            );
            // The records the fake helper writes need `ls` and `env`: here
            // they fail quietly, only the lines below matter.
            ONLY_ITS_SHELL.set(true);
            let answer = fake.run("why?", Duration::from_secs(30), &AtomicBool::new(false));
            ONLY_ITS_SHELL.set(false);
            assert_eq!(answer.unwrap(), "Because.");
            assert!(
                !fake.seen.join("started").exists(),
                "{}",
                fake.seen("started")
            );
            assert!(!fake.seen.join("ran").exists());
        }

        #[test]
        fn codexs_folder_must_be_a_folder_in_the_real_home() {
            let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-codex-paths").unwrap();
            let home = dir.path().join("home");
            let folder = dir.path().join("ask");
            fs::create_dir_all(&home).unwrap();
            fs::create_dir_all(&folder).unwrap();
            let real_home = fs::canonicalize(&home).unwrap();
            // Not there yet: named as it will be.
            let (codex_home, real_folder) = codex_paths(&home, &folder).unwrap();
            assert_eq!(codex_home, real_home.join(".codex"));
            assert_eq!(real_folder, fs::canonicalize(&folder).unwrap());
            // A link, here to the home folder itself: refused.
            std::os::unix::fs::symlink(&home, home.join(".codex")).unwrap();
            let err = codex_paths(&home, &folder).unwrap_err();
            assert!(err.contains("is a link or a file"), "{err}");
            fs::remove_file(home.join(".codex")).unwrap();
            fs::create_dir(home.join(".codex")).unwrap();
            assert!(codex_paths(&home, &folder).is_ok());
            // A home folder or an ask folder that can't be resolved.
            assert!(codex_paths(&dir.path().join("missing"), &folder).is_err());
            assert!(codex_paths(&home, &dir.path().join("missing")).is_err());
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn a_refusal_ends_the_run_even_when_a_child_holds_the_output_open() {
            let fake = fake_codex(
                r#"echo '{"type":"item.started","item":{"type":"command_execution"}}'
sleep 30 &
exit 0"#,
            );
            let started = Instant::now();
            let err = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap_err();
            assert!(err.contains("(command_execution)"), "{err}");
            assert!(started.elapsed() < Duration::from_secs(10));
        }

        #[test]
        fn an_npm_launcher_is_a_script() {
            let fake = fake_codex("exit 0");
            assert!(is_script(&fake.agent.program));
            assert!(!is_script(Path::new("/bin/sh")));
            assert!(!is_script(&fake.dir.path().join("missing")));
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn codex_without_a_sign_in_says_what_to_do() {
            let fake = fake_codex(
                "echo 'Error: Not logged in. Run `codex login` or set CODEX_API_KEY.' >&2\nexit 1",
            );
            let err = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap_err();
            assert_eq!(err, codex::NOT_SIGNED_IN);
        }

        /// The agent itself exits at once; a child of it lives on, holding
        /// the agent's output open.
        const LEFT_BEHIND: &str = "sleep 30 &\nexit 0";

        #[test]
        fn a_stop_also_ends_what_an_agent_left_behind() {
            let fake = fake(LEFT_BEHIND);
            let stop = AtomicBool::new(false);
            let started = Instant::now();
            let err = thread::scope(|scope| {
                scope.spawn(|| {
                    thread::sleep(Duration::from_millis(300));
                    stop.store(true, Ordering::Relaxed);
                });
                fake.run("why?", Duration::from_secs(30), &stop)
                    .unwrap_err()
            });
            assert_eq!(err, STOPPED);
            assert!(started.elapsed() < Duration::from_secs(10));
        }

        #[test]
        fn the_time_limit_also_ends_what_an_agent_left_behind() {
            let fake = fake(LEFT_BEHIND);
            let started = Instant::now();
            let err = fake
                .run("why?", Duration::from_millis(300), &AtomicBool::new(false))
                .unwrap_err();
            assert!(err.contains("didn't answer within"), "{err}");
            assert!(started.elapsed() < Duration::from_secs(10));
        }

        #[test]
        fn a_helper_the_agent_left_behind_ends_with_its_answer() {
            use std::io::Read;
            use std::os::unix::ffi::OsStrExt;
            use std::os::unix::fs::OpenOptionsExt;
            // The helper writes to a named pipe the test reads, not to the
            // agent's pipes: the answer is whole while the helper still
            // runs, and the named pipe ends when the helper does.
            let helper = r#"exec 3>"$seen/hold"
sleep 30 </dev/null >&3 2>&3 3>&- &
exec 3>&-"#;
            let fake = fake(&format!("{helper}\n{ANSWER}"));
            let hold = fake.dir.path().join("seen/hold");
            let name = std::ffi::CString::new(hold.as_os_str().as_bytes()).unwrap();
            // SAFETY: plain system call with a valid, NUL-terminated string.
            assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
            // Without blocking: opened before the helper opens its end, and
            // read while the helper may still hold it.
            let mut reader = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&hold)
                .unwrap();

            let answer = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(false))
                .unwrap();
            assert_eq!(answer, "Because.");
            let waited = Instant::now();
            loop {
                match reader.read(&mut [0; 16]) {
                    // Nobody holds the other end any more.
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => panic!("reading the named pipe: {e}"),
                }
                assert!(
                    waited.elapsed() < Duration::from_secs(10),
                    "the helper still runs"
                );
                thread::sleep(Duration::from_millis(20));
            }
        }

        #[test]
        fn an_ask_stopped_before_the_agent_starts_starts_nothing() {
            let fake = fake(ANSWER);
            let err = fake
                .run("why?", Duration::from_secs(30), &AtomicBool::new(true))
                .unwrap_err();
            assert_eq!(err, STOPPED);
            assert!(!fake.dir.path().join("seen/args").exists());
        }

        #[test]
        fn output_that_is_there_counts_even_at_the_deadline() {
            let ready = || {
                let (tx, rx) = std::sync::mpsc::channel();
                tx.send(Output {
                    bytes: b"answer".to_vec(),
                    truncated: false,
                })
                .unwrap();
                (tx, rx)
            };
            let running = AtomicBool::new(false);
            let past = Instant::now();

            let (_tx, rx) = ready();
            let output = collect(&rx, &running, &OnceLock::new(), past).ok().unwrap();
            assert_eq!(output.bytes, b"answer");
            // Nothing there yet at the deadline; a reader that is gone.
            assert_eq!(
                collect(&rx, &running, &OnceLock::new(), past).err(),
                Some(Ended::TooLong)
            );
            drop(_tx);
            assert_eq!(
                collect(&rx, &running, &OnceLock::new(), past).err(),
                Some(Ended::Lost)
            );
            // A stop wins over output that is there, and so does a refusal.
            let (_tx, rx) = ready();
            let stopped = AtomicBool::new(true);
            assert_eq!(
                collect(&rx, &stopped, &OnceLock::new(), past).err(),
                Some(Ended::Stopped)
            );
            let refused = OnceLock::from("no".to_owned());
            assert_eq!(
                collect(&rx, &running, &refused, past).err(),
                Some(Ended::Refused)
            );
        }
    }
}
