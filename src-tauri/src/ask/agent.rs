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
//! - has **one deadline**, [`ASK_LIMIT`], and can be stopped: then the
//!   process (on Unix its whole process group) is killed, also when only a
//!   child of the agent is left holding its output open;
//! - has its output capped.
//!
//! The program itself is the user's: [`Agent::find`] takes only a `claude`
//! that nobody else on the computer could replace (see [`look`]).
//!
//! Policy settings and hooks an organization manages still apply: they are
//! the administrator's, not the repository's.

use crate::git::{ASK_PREFIX, TempDir, private_dir};
use crate::process::{Output, has_exited, kill, read_capped_in_thread};
use serde::Deserialize;
#[cfg(unix)]
use std::ffi::OsString;
use std::io::Write;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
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
];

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
    /// [`look`]).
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
                Found::Program => {
                    return Ok(Self {
                        program: place.clone(),
                        home,
                    });
                }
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

/// What [`look`] finds at a place where `claude` may be.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    /// A file that may be executed and that only the user or an
    /// administrator can replace.
    Program,
    /// No file that may be executed.
    Nothing,
    /// A file that may be executed, but that someone else on this computer
    /// could replace: never started.
    Unguarded,
}

/// Most symlinks followed from a place to its file.
#[cfg(unix)]
const MAX_LINKS: usize = 8;

/// Groups whose members administer the computer (they can become root): a
/// folder they can write to is still guarded. Homebrew's `bin` is writable
/// by macOS's `admin` group (80).
#[cfg(target_os = "macos")]
const ADMIN_GROUPS: &[u32] = &[0, 80];
#[cfg(all(unix, not(target_os = "macos")))]
const ADMIN_GROUPS: &[u32] = &[0];

/// Looks for a program at `path`. Installers make `claude` a symlink, so
/// links are followed one at a time, and at each step [`guarded`] must hold:
/// for the place of the link as for the file it leads to.
#[cfg(unix)]
fn look(path: &Path) -> Found {
    use std::os::unix::fs::PermissionsExt;
    let runs = |meta: &std::fs::Metadata| meta.is_file() && meta.permissions().mode() & 0o111 != 0;
    // Through every link at once: is there a program at all?
    if !std::fs::metadata(path).is_ok_and(|meta| runs(&meta)) {
        return Found::Nothing;
    }
    let mut at = path.to_owned();
    for _ in 0..MAX_LINKS {
        if !guarded(&at) {
            return Found::Unguarded;
        }
        let Ok(meta) = std::fs::symlink_metadata(&at) else {
            return Found::Nothing;
        };
        if !meta.file_type().is_symlink() {
            return match runs(&meta) {
                true => Found::Program,
                false => Found::Nothing,
            };
        }
        let Ok(target) = std::fs::read_link(&at) else {
            return Found::Nothing;
        };
        // A relative target starts at the link's folder; `join` keeps an
        // absolute one as it is.
        at = match at.parent() {
            Some(folder) => folder.join(target),
            None => target,
        };
    }
    Found::Nothing
}

/// True when only the user or an administrator can change what `path`
/// names: `path` and every folder on the way to it are owned by the user or
/// root, and nobody else can write to them. In a folder with the sticky bit
/// (like `/tmp`) only a file's owner can replace it, so such a folder
/// counts as guarded, and what it holds is checked by its own owner.
#[cfg(unix)]
fn guarded(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no failure case and touches no memory.
    let me = unsafe { libc::geteuid() };
    path.ancestors()
        .filter(|part| !part.as_os_str().is_empty())
        .all(|part| {
            std::fs::symlink_metadata(part).is_ok_and(|meta| {
                let mode = meta.mode();
                let sticky = meta.is_dir() && mode & 0o1000 != 0;
                let others_write =
                    mode & 0o002 != 0 || (mode & 0o020 != 0 && !ADMIN_GROUPS.contains(&meta.gid()));
                // A link's own mode means nothing: its owner decides where
                // it leads, and its folder who may replace it.
                (meta.uid() == me || meta.uid() == 0)
                    && (meta.file_type().is_symlink() || sticky || !others_write)
            })
        })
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
    #[cfg(unix)]
    {
        // Own process group, so a stop can kill the agent and any child.
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start Claude Code: {e}"))?;

    // Pipes are drained in threads so the agent never blocks on a full pipe.
    if let Some(mut pipe) = child.stdin.take() {
        thread::spawn(move || {
            // It may exit before reading everything; not an error here.
            let _ = pipe.write_all(prompt.as_bytes());
        });
    }
    let stdout = read_capped_in_thread(child.stdout.take(), MAX_OUTPUT);
    let stderr = read_capped_in_thread(child.stderr.take(), MAX_OUTPUT);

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
        match has_exited(&mut child) {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => return Err(format!("Claude Code: {e}")),
        }
        if stop.load(Ordering::Relaxed) {
            kill(child);
            return Err(STOPPED.to_owned());
        }
        if Instant::now() >= deadline {
            kill(child);
            return Err(too_long());
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    }

    // A child of the agent could keep the pipes open after it exits: the
    // stop flag and the deadline still apply while collecting the output.
    let collect = |rx: &Receiver<Output>| -> Result<Output, String> {
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(STOPPED.to_owned());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(too_long());
            }
            match rx.recv_timeout(left.min(Duration::from_millis(50))) {
                Ok(output) => return Ok(output),
                Err(RecvTimeoutError::Timeout) => {}
                // The reading thread always sends; without it nothing can come.
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Claude Code's answer could not be read".to_owned());
                }
            }
        }
    };
    let collected = collect(&stdout).and_then(|out| Ok((out, collect(&stderr)?)));
    let (stdout, stderr) = match collected {
        Ok(outputs) => outputs,
        Err(e) => {
            // The agent has exited but isn't reaped yet, so its group is
            // still its own: this ends whatever is left of it.
            kill(child);
            return Err(e);
        }
    };
    // The agent has exited: this only collects its status.
    let status = child.wait().map_err(|e| format!("Claude Code: {e}"))?;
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
/// `result` is its message (e.g. that the user isn't signed in), and the
/// exit code is 1.
fn parse(stdout: &[u8], stderr: &[u8], code: Option<i32>) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(rename = "type")]
        kind: String,
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        result: Option<String>,
    }
    match serde_json::from_slice::<Reply>(stdout) {
        Ok(reply) if reply.kind == "result" => match (reply.is_error, reply.result) {
            (false, Some(text)) if !text.trim().is_empty() => Ok(text),
            (false, _) => Err("Claude Code returned an empty answer".to_owned()),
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
            br#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in"}"#;
        assert_eq!(
            parse(failed, b"log line", Some(1)).unwrap_err(),
            "Claude Code: Not logged in"
        );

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
        fn a_program_is_an_executable_file() {
            let fake = fake(ANSWER);
            assert_eq!(look(&fake.agent.program), Found::Program);
            assert_eq!(look(fake.dir.path()), Found::Nothing);
            assert_eq!(look(&fake.dir.path().join("seen/none")), Found::Nothing);
            let plain = fake.dir.path().join("plain");
            fs::write(&plain, "text").unwrap();
            assert_eq!(look(&plain), Found::Nothing);
        }

        #[test]
        fn a_program_others_could_replace_is_not_used() {
            use std::os::unix::fs::{MetadataExt, symlink};
            let fake = fake(ANSWER);
            let mode = |path: &Path, mode: u32| {
                fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap()
            };

            // Through a link, relative or absolute, as installers make it.
            let links = fake.dir.path().join("links");
            fs::create_dir(&links).unwrap();
            mode(&links, 0o755);
            symlink("../claude", links.join("relative")).unwrap();
            symlink(&fake.agent.program, links.join("absolute")).unwrap();
            assert_eq!(look(&links.join("relative")), Found::Program);
            assert_eq!(look(&links.join("absolute")), Found::Program);

            // A folder anyone can write to: the program in it, and a link
            // to that program from a folder that is fine.
            let shared = fake.dir.path().join("shared");
            fs::create_dir(&shared).unwrap();
            let program = shared.join("claude");
            fs::copy(&fake.agent.program, &program).unwrap();
            mode(&program, 0o755);
            symlink(&program, links.join("to-shared")).unwrap();
            mode(&shared, 0o755);
            assert_eq!(look(&program), Found::Program);
            mode(&shared, 0o777);
            assert_eq!(look(&program), Found::Unguarded);
            assert_eq!(look(&links.join("to-shared")), Found::Unguarded);
            // With the sticky bit (like /tmp) only its owner can replace it.
            mode(&shared, 0o1777);
            assert_eq!(look(&program), Found::Program);
            // Writable by a group that doesn't administer the computer.
            if !ADMIN_GROUPS.contains(&fs::metadata(&shared).unwrap().gid()) {
                mode(&shared, 0o775);
                assert_eq!(look(&program), Found::Unguarded);
            }
            mode(&shared, 0o755);

            // A file anyone can write to.
            mode(&program, 0o757);
            assert_eq!(look(&program), Found::Unguarded);
            assert_eq!(look(&links.join("to-shared")), Found::Unguarded);
            mode(&program, 0o755);
            assert_eq!(look(&links.join("to-shared")), Found::Program);

            // A link that leads nowhere, or back to itself.
            symlink("missing", links.join("dangling")).unwrap();
            symlink("loop", links.join("loop")).unwrap();
            assert_eq!(look(&links.join("dangling")), Found::Nothing);
            assert_eq!(look(&links.join("loop")), Found::Nothing);
        }
    }
}
