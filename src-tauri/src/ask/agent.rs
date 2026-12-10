//! Starts the agent of "ask why": Claude Code, headless (`claude -p`), as a
//! plain text-in, text-out program.
//!
//! What it is asked about comes from an untrusted repository, so text in a
//! file or a commit message may try to steer it. Each run:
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
//!   environment is only `HOME`, `USER`, `LOGNAME` and the system's `PATH`,
//!   so `ANTHROPIC_API_KEY` and the like are not passed on. (`--bare` would
//!   be simpler, but it accepts only an API key.) A proxy set in the
//!   environment isn't passed on either;
//! - **always asks Sonnet** (`--model sonnet`, the alias, so it follows
//!   the newest Sonnet without an app update), whatever model the user's
//!   Claude Code uses by default: fast enough for a short answer, and
//!   lighter on the user's quota than Opus (T292);
//! - has **one deadline**, [`ASK_LIMIT`], and can be stopped: then the
//!   process and every process in its group are killed (its process group
//!   on Unix, its job object on Windows; see `crate::process` for what each
//!   covers), also when only a child of the agent is left holding its output
//!   open;
//! - has its output capped.
//!
//! The program itself is the user's: [`Agent::find`] takes only a `claude`
//! that nobody else on the computer could replace, and starts it by its
//! real path (see [`crate::program::look`]).
//!
//! Policy settings and hooks an organization manages still apply: they are
//! the administrator's, not the repository's.

use crate::git::{ASK_PREFIX, TempDir, private_dir};
use crate::process::{Output, has_exited, kill, kill_group, read_capped_in_thread, spawn};
#[cfg(unix)]
use crate::program::{Found, look};
use serde::Deserialize;
#[cfg(unix)]
use std::ffi::OsString;
use std::io::Write;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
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

/// The options of every run, before `--system-prompt <ClueDiff's own>`. See
/// the module comment for each.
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

/// What to do when Claude Code isn't signed in. Its own message ("Not logged
/// in · Please run /login") names a command of its own interactive mode.
pub(crate) const NOT_SIGNED_IN: &str = "Claude Code isn't signed in. Run `claude` once in a \
     terminal and sign in, then ask again.";

/// The Claude Code program and the home folder it signs in from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Agent {
    pub(crate) program: PathBuf,
    pub(crate) home: PathBuf,
}

impl Agent {
    /// The user's Claude Code, or an error that says where ClueDiff looked.
    /// Never through a shell: an app started from Finder gets the system's
    /// `PATH`, without the folders a shell profile adds, so the usual
    /// install folders are tried first, then the `PATH`. A `claude` that
    /// someone else on the computer could replace is passed over (see
    /// [`crate::program::look`]), and the one taken is started by its real path.
    #[cfg(unix)]
    pub(crate) fn find() -> Result<Self, String> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .ok_or("ask why needs the HOME folder, which isn't set")?;
        let places = candidates(&home, std::env::var_os("PATH"));
        let mut unguarded = None;
        for place in &places {
            match look(place) {
                Found::Program(program) => return Ok(Self { program, home }),
                Found::Unguarded => {
                    unguarded.get_or_insert(place);
                }
                Found::Nothing => {}
            }
        }
        Err(match unguarded {
            Some(place) => format!(
                "ClueDiff doesn't start the Claude Code at {}: someone else on this computer \
                 could replace it (the file, or a folder on the way to it, isn't owned by you \
                 or root, or others can write to it).",
                place.display()
            ),
            None => format!(
                "Claude Code not found. ClueDiff looked for `claude` in {} and in the PATH. \
                 Install Claude Code and sign in, then ask again.",
                places[..INSTALL_FOLDERS]
                    .iter()
                    .map(|p| p.parent().unwrap_or(p).display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        })
    }

    /// Not on Windows yet: where Claude Code installs and which variables
    /// its sign-in needs there is untested.
    #[cfg(not(unix))]
    pub(crate) fn find() -> Result<Self, String> {
        Err("ask why isn't available on Windows yet".to_owned())
    }
}

/// How many of [`candidates`] are install folders (the rest is the `PATH`).
#[cfg(unix)]
const INSTALL_FOLDERS: usize = 4;

/// Where `claude` may be, in order: its installer's folder, its older
/// local install, Homebrew's two folders, then each absolute folder of
/// `path`.
#[cfg(unix)]
fn candidates(home: &Path, path: Option<OsString>) -> Vec<PathBuf> {
    let mut places = vec![
        home.join(".local/bin/claude"),
        home.join(".claude/local/claude"),
        PathBuf::from("/opt/homebrew/bin/claude"),
        PathBuf::from("/usr/local/bin/claude"),
    ];
    if let Some(path) = path {
        places.extend(
            std::env::split_paths(&path)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join("claude")),
        );
    }
    places
}

/// Why [`collect`] ended without the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    Stopped,
    TooLong,
    /// The reading thread is gone without sending: nothing can come.
    Lost,
}

/// What a reading thread got from one of the agent's pipes, waiting for it
/// until `deadline` or until `stop` is set. Output that is already there
/// counts even at the deadline: the agent made it in time.
fn collect(rx: &Receiver<Output>, stop: &AtomicBool, deadline: Instant) -> Result<Output, Ended> {
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Ended::Stopped);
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

    let mut cmd = Command::new(&agent.program);
    cmd.args(OPTIONS)
        .arg("--system-prompt")
        .arg(system_prompt)
        .current_dir(folder.path())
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
    // A stop that came while the program was looked for: nothing starts.
    if stop.load(Ordering::Relaxed) {
        return Err(STOPPED.to_owned());
    }
    // In a process group (Unix) or job (Windows) of its own, so a stop can
    // kill the agent and any child.
    let mut process = spawn(&mut cmd).map_err(|e| format!("could not start Claude Code: {e}"))?;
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
    let stdout = read_capped_in_thread(process.child.stdout.take(), MAX_OUTPUT);
    let stderr = read_capped_in_thread(process.child.stderr.take(), MAX_OUTPUT);

    let too_long = || {
        format!(
            "Claude Code didn't answer within {} s and was stopped",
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
            Err(e) => return Err(format!("Claude Code: {e}")),
        }
        if stop.load(Ordering::Relaxed) {
            kill(process);
            return Err(STOPPED.to_owned());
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
    let collected = collect(&stdout, stop, deadline)
        .and_then(|out| Ok((out, collect(&stderr, stop, deadline)?)));
    let (stdout, stderr) = match collected {
        Ok(outputs) => outputs,
        Err(ended) => {
            // The agent has exited but isn't reaped yet, so its group is
            // still its own: this ends whatever is left of it.
            kill(process);
            return Err(match ended {
                Ended::Stopped => STOPPED.to_owned(),
                Ended::TooLong => too_long(),
                Ended::Lost => "Claude Code's answer could not be read".to_owned(),
            });
        }
    };
    // The answer is whole. A child the agent left behind (one that closed
    // its output) ends here too, while the unreaped agent still keeps the
    // group's id; with it goes whoever kept the prompt's pipe open.
    kill_group(&process);
    // The agent has exited: this only collects its status.
    let status = process
        .child
        .wait()
        .map_err(|e| format!("Claude Code: {e}"))?;
    if stdout.truncated {
        return Err(format!(
            "Claude Code's answer is larger than {} KiB",
            MAX_OUTPUT / 1024
        ));
    }
    parse(&stdout.bytes, &stderr.bytes, status.code())
}

/// The answer in the agent's output: one JSON object,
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
fn shortened(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(MAX_ERROR_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        /// A stand-in for `claude`: a shell script that records how it was
        /// started (in `seen/`, next to it), then runs `then`.
        struct Fake {
            dir: TempDir,
            agent: Agent,
        }

        fn fake(then: &str) -> Fake {
            let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-fake-agent").unwrap();
            let seen = dir.path().join("seen");
            fs::create_dir(&seen).unwrap();
            let program = dir.path().join("claude");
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
            fs::write(&program, script).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            let agent = Agent {
                program,
                home: dir.path().join("home"),
            };
            Fake { dir, agent }
        }

        impl Fake {
            fn seen(&self, what: &str) -> String {
                fs::read_to_string(self.dir.path().join("seen").join(what)).unwrap()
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
                        "HOME", "PATH", "USER", "LOGNAME", "PWD", "OLDPWD", "SHLVL", "_"
                    ]
                    .contains(&name),
                    "unexpected variable {name}"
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
            let places = candidates(home, Some(path));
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
            assert_eq!(candidates(home, None).len(), INSTALL_FOLDERS);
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
            let output = collect(&rx, &running, past).ok().unwrap();
            assert_eq!(output.bytes, b"answer");
            // Nothing there yet at the deadline; a reader that is gone.
            assert_eq!(collect(&rx, &running, past).err(), Some(Ended::TooLong));
            drop(_tx);
            assert_eq!(collect(&rx, &running, past).err(), Some(Ended::Lost));
            // A stop wins over output that is there.
            let (_tx, rx) = ready();
            let stopped = AtomicBool::new(true);
            assert_eq!(collect(&rx, &stopped, past).err(), Some(Ended::Stopped));
        }
    }
}
