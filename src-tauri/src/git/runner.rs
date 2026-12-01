//! The hardened git runner. Every git command in Whylens goes through [`Git`].
//!
//! The repositories Whylens opens are untrusted: their config, hooks and
//! file names may have been prepared by an agent or a stranger. Each call:
//!
//! - **writes nothing to the repository** that a read can avoid:
//!   `GIT_OPTIONAL_LOCKS=0`, `diff.autoRefreshIndex=false`,
//!   `core.untrackedCache=false`, `core.splitIndex=false`;
//! - **runs no program the repository configures**: hooks point to a folder
//!   that never exists (`core.hooksPath`), `core.fsmonitor=false`,
//!   `log.showSignature=false`, no pager; diffs add `--no-ext-diff
//!   --no-textconv`, and worktree files are hashed with `--no-filters`;
//! - **never uses the network**: `protocol.allow=never` blocks every
//!   transport (also the lazy fetch of a partial clone, on any git version),
//!   plus `GIT_NO_LAZY_FETCH=1` and `GIT_TERMINAL_PROMPT=0`;
//! - ignores `GIT_*` variables inherited from the environment;
//! - has **one deadline** for the whole call, output collection included;
//!   on timeout the process (on Unix its whole process group) is killed;
//! - caps git's output, so a huge answer can't exhaust memory.

use super::temp::private_dir;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// Timeout for one ordinary git call.
pub(crate) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum bytes read from git's stdout (and stderr) in one call.
pub(crate) const MAX_OUTPUT: usize = 64 * 1024 * 1024;
/// Oldest git Whylens supports: `worktree list -z` and a boolean
/// `core.fsmonitor` both arrived in git 2.36.
pub(crate) const MIN_GIT_VERSION: (u32, u32) = (2, 36);

/// `-c` settings passed to every git call. They override every config file.
const HARDENED_CONFIG: &[&str] = &[
    "core.fsmonitor=false",
    "diff.autoRefreshIndex=false",
    "core.untrackedCache=false",
    "core.splitIndex=false",
    "log.showSignature=false",
    "core.quotePath=false",
    "protocol.allow=never",
];

/// Environment set on every git call, after removing all inherited `GIT_*`.
const HARDENED_ENV: &[(&str, &str)] = &[
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_LITERAL_PATHSPECS", "1"),
    ("GIT_PAGER", "cat"),
];

/// Flags for every `git diff`: no external diff tool, no textconv.
pub(crate) const DIFF_FLAGS: &[&str] = &["--no-ext-diff", "--no-textconv", "--no-color"];

/// One hardened git call.
pub(crate) struct Git {
    dir: PathBuf,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    stdin: Option<Vec<u8>>,
    timeout: Duration,
    max_output: usize,
}

impl Git {
    /// A git call that runs in `dir` (`git -C <dir>`).
    pub(crate) fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            args: Vec::new(),
            env: Vec::new(),
            stdin: None,
            timeout: DEFAULT_TIMEOUT,
            max_output: MAX_OUTPUT,
        }
    }

    pub(crate) fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    pub(crate) fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }

    pub(crate) fn env(mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.env
            .push((key.as_ref().to_owned(), value.as_ref().to_owned()));
        self
    }

    pub(crate) fn stdin(mut self, data: Vec<u8>) -> Self {
        self.stdin = Some(data);
        self
    }

    pub(crate) fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    #[cfg(test)]
    pub(crate) fn max_output(mut self, bytes: usize) -> Self {
        self.max_output = bytes;
        self
    }

    fn command(&self) -> Result<Command, String> {
        // Hooks live in a folder that is never created: no hook can run,
        // whatever `.git/hooks` or the repo's `core.hooksPath` contain.
        let mut hooks = OsString::from("core.hooksPath=");
        hooks.push(private_dir()?.join("no-hooks"));

        let mut cmd = Command::new("git");
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(&key);
            }
        }
        for (key, value) in HARDENED_ENV {
            cmd.env(key, value);
        }
        for (key, value) in &self.env {
            cmd.env(key, value);
        }
        cmd.arg("--no-pager").arg("-C").arg(&self.dir);
        for setting in HARDENED_CONFIG {
            cmd.arg("-c").arg(setting);
        }
        cmd.arg("-c").arg(hooks);
        cmd.args(&self.args);
        #[cfg(unix)]
        {
            // Own process group, so a timeout can kill git and any child.
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        Ok(cmd)
    }

    /// Name of the git subcommand, for error messages.
    fn name(&self) -> String {
        self.args
            .first()
            .map(|a| a.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Runs git and returns its stdout. Fails on a non-zero exit, on a
    /// timeout, or when the output is larger than the cap.
    pub(crate) fn run(self) -> Result<Vec<u8>, String> {
        let name = self.name();
        let timed_out = || format!("git {name} timed out after {}s", self.timeout.as_secs_f32());
        let mut cmd = self.command()?;
        cmd.stdin(if self.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

        let deadline = Instant::now() + self.timeout;
        let mut child = cmd.spawn().map_err(|e| format!("could not run git: {e}"))?;

        // Pipes are drained in threads so git never blocks on a full pipe.
        if let (Some(data), Some(mut pipe)) = (self.stdin, child.stdin.take()) {
            thread::spawn(move || {
                // Git may exit before reading everything; that's not an error here.
                let _ = pipe.write_all(&data);
            });
        }
        let stdout = read_capped_in_thread(child.stdout.take(), self.max_output);
        let stderr = read_capped_in_thread(child.stderr.take(), self.max_output);

        let mut pause = Duration::from_millis(1);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(e) => {
                    kill(&mut child);
                    return Err(format!("git {name}: {e}"));
                }
            }
            if Instant::now() >= deadline {
                kill(&mut child);
                return Err(timed_out());
            }
            thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(50));
        };

        // A child of git could keep the pipes open after git exits: the
        // same deadline applies to collecting the output.
        let collect = |rx: &Receiver<Output>| {
            rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        };
        let (Ok(stdout), Ok(stderr)) = (collect(&stdout), collect(&stderr)) else {
            kill(&mut child);
            return Err(timed_out());
        };
        if stdout.truncated || stderr.truncated {
            return Err(format!(
                "git {name}: output larger than {} bytes",
                self.max_output
            ));
        }
        if !status.success() {
            return Err(format!(
                "git {name} failed: {}",
                String::from_utf8_lossy(&stderr.bytes).trim()
            ));
        }
        Ok(stdout.bytes)
    }
}

struct Output {
    bytes: Vec<u8>,
    /// More than the cap was available; the rest was not read.
    truncated: bool,
}

/// Reads up to `cap` bytes in a thread. Past the cap it stops reading and
/// closes the pipe, so git gets an error instead of blocking.
fn read_capped_in_thread<R: Read + Send + 'static>(
    pipe: Option<R>,
    cap: usize,
) -> Receiver<Output> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = pipe {
            let _ = pipe.take(cap as u64 + 1).read_to_end(&mut bytes);
        }
        let truncated = bytes.len() > cap;
        bytes.truncate(cap);
        let _ = tx.send(Output { bytes, truncated });
    });
    rx
}

/// Kills git and, on Unix, every process in its group.
fn kill(child: &mut Child) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: plain system call; the group id is git's own pid (set
        // with `process_group(0)`), so only git and its children are hit.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Returns the output of `git --version`, e.g. `git version 2.50.1`.
pub fn version() -> Result<String, String> {
    let out = Git::new(".").arg("--version").run()?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Fails with a clear message when the installed git is older than
/// [`MIN_GIT_VERSION`]. Checked once per app run.
pub(crate) fn ensure_supported_git() -> Result<(), String> {
    static CHECK: OnceLock<Result<(), String>> = OnceLock::new();
    CHECK
        .get_or_init(|| {
            let v = version()?;
            let (major, minor) = MIN_GIT_VERSION;
            match parse_version(&v) {
                Some(found) if found >= MIN_GIT_VERSION => Ok(()),
                _ => Err(format!(
                    "Whylens needs git {major}.{minor} or newer; found: {v}"
                )),
            }
        })
        .clone()
}

/// `git version 2.54.0 (Apple Git-157)` or `git version 2.45.1.windows.1`
/// → `(2, 54)` or `(2, 45)`.
pub(crate) fn parse_version(output: &str) -> Option<(u32, u32)> {
    let number = output
        .strip_prefix("git version ")?
        .split_whitespace()
        .next()?;
    let mut parts = number.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}
