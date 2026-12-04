//! The hardened git runner. Every git command in ClueDiff goes through [`Git`].
//!
//! The repositories ClueDiff opens are untrusted: their config, hooks and
//! file names may have been prepared by an agent or a stranger. Each call:
//!
//! - **never reads the repository's config**: every call names a private
//!   git folder (`GIT_DIR`), the trusted view of the repository built by
//!   [`super::view`], or one of ClueDiff's own; a call without one is
//!   refused (only `git --version` and `git init` need none). Git never
//!   looks for a repository itself, which would read the repository's config
//!   and the files it names (`include.path`, `objects/info/alternates`, …);
//! - **writes nothing to the repository** that a read can avoid:
//!   `GIT_OPTIONAL_LOCKS=0`, `diff.autoRefreshIndex=false`,
//!   `core.untrackedCache=false`, `core.splitIndex=false`;
//! - **runs no program the repository configures**: hook folders point to
//!   a folder that never exists (`core.hooksPath`), `core.fsmonitor=false`,
//!   `log.showSignature=false`, no pager; diffs add `--no-ext-diff
//!   --no-textconv`, and worktree files are hashed with `--no-filters`.
//!   Git also runs hooks declared in config (`hook.<name>.command`), which
//!   no setting turns off; they fire when git writes an index or a ref, so
//!   ClueDiff never writes either in the repository's context (the snapshot
//!   writes its index in a private git folder, see `snapshot` in `git.rs`);
//! - **never uses the network and runs no remote helper**: the only git
//!   operation ClueDiff runs that could reach a remote is the lazy fetch of
//!   a partial clone's missing objects, and `--no-lazy-fetch` (plus
//!   `GIT_NO_LAZY_FETCH=1`, for git's own subprocesses) turns it off. Git
//!   older than 2.45 lacks that switch, so ClueDiff refuses it (an older
//!   git also writes to the repository's config while trying a lazy
//!   fetch). As a second line: `GIT_ALLOW_PROTOCOL` allows only a random,
//!   unguessable protocol name (see [`allowed_protocol`]) and overrides the
//!   repository's config (which could re-enable a protocol with
//!   `protocol.<name>.allow`); plus `protocol.allow=never` and
//!   `GIT_TERMINAL_PROMPT=0`;
//! - **shows the repository's real objects**: replacement objects
//!   (`git replace`, `refs/replace/`) are off (`--no-replace-objects`,
//!   `GIT_NO_REPLACE_OBJECTS=1`). Otherwise a repository could make a
//!   commit or a file show content it doesn't have;
//! - ignores `GIT_*` variables inherited from the environment;
//! - has **one deadline** for the whole call, output collection included
//!   (and optionally a shared deadline for a series of calls), never later
//!   than the deadline of the request it is part of (see
//!   [`super::request`]); on timeout the process (on Unix its whole process
//!   group) is killed;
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
/// Oldest git ClueDiff supports: `--no-lazy-fetch` arrived in git 2.45
/// (`worktree list -z` and a boolean `core.fsmonitor` in 2.36).
pub(crate) const MIN_GIT_VERSION: (u32, u32) = (2, 45);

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
/// (`GIT_ALLOW_PROTOCOL` is set separately: see [`allowed_protocol`].)
const HARDENED_ENV: &[(&str, &str)] = &[
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_LITERAL_PATHSPECS", "1"),
    ("GIT_PAGER", "cat"),
    ("GIT_NO_REPLACE_OBJECTS", "1"),
];

/// Flags for every `git diff`, overriding what the repository's config
/// could set: no external diff tool, no textconv; paths from the
/// repository's top, never relative to the opened folder
/// (`diff.relative`), which would also leave files out; changed submodules
/// always listed (`diff.ignoreSubmodules`, `submodule.<name>.ignore` could
/// hide them); git's default rename limit (`diff.renameLimit`); git's own
/// order (`diff.orderFile` could reorder the list, and a missing order file
/// would make every comparison fail; Git for Windows reads `/dev/null` as
/// `nul`).
pub(crate) const DIFF_FLAGS: &[&str] = &[
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--no-relative",
    "--ignore-submodules=none",
    "-l1000",
    "-O/dev/null",
];

/// The only entry of `GIT_ALLOW_PROTOCOL`: `cluediff_` plus 128 random bits,
/// new for each app run. A second line of defence: with lazy fetching off,
/// git doesn't look for a transport at all.
///
/// An allowlist entry must not match anything a repository can name. A
/// remote can ask for any helper (`::x` asks for one with an empty name,
/// `remote.<name>.vcs` for any name), and git runs helper `<name>` as its
/// command `remote-<name>`, which the repository can define as an alias.
/// So the entry is never empty and can't be guessed: the repository can't
/// read it, and the code that makes it is public but the bits aren't.
pub(crate) fn allowed_protocol() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        // `RandomState` is seeded from the OS's random generator.
        use std::hash::BuildHasher;
        let state = std::collections::hash_map::RandomState::new();
        format!(
            "cluediff_{:016x}{:016x}",
            state.hash_one(1u8),
            state.hash_one(2u8)
        )
    })
}

/// Tests: one git call as [`GIT_CALLS`] records it.
#[cfg(test)]
#[derive(Debug, Clone)]
pub(crate) struct GitCall {
    /// The folder git runs in (`-C`).
    pub(crate) dir: PathBuf,
    /// The arguments after the hardening options.
    pub(crate) args: Vec<OsString>,
    /// The `GIT_DIR` it gets, if any.
    pub(crate) git_dir: Option<OsString>,
}

#[cfg(test)]
thread_local! {
    /// Tests: when `Some`, every git this thread starts, in order.
    pub(crate) static GIT_CALLS: std::cell::RefCell<Option<Vec<GitCall>>> =
        const { std::cell::RefCell::new(None) };
}

/// One hardened git call.
pub(crate) struct Git {
    dir: PathBuf,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    stdin: Option<Vec<u8>>,
    timeout: Duration,
    /// A deadline shared with other calls (e.g. one check of many).
    deadline: Option<Instant>,
    max_output: usize,
    /// Any output on stderr fails the call (see [`Git::fail_on_stderr`]),
    /// except lines this accepts.
    fail_on_stderr: Option<fn(&str) -> bool>,
    /// Exit codes that count as success.
    success_codes: &'static [i32],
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
            deadline: None,
            max_output: MAX_OUTPUT,
            fail_on_stderr: None,
            success_codes: &[0],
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

    /// Ends the call at `deadline` at the latest, even if its own timeout
    /// would allow longer.
    pub(crate) fn deadline(mut self, deadline: Instant) -> Self {
        self.deadline = Some(deadline);
        self
    }

    /// A lower output cap than [`MAX_OUTPUT`] for this call.
    pub(crate) fn max_output(mut self, bytes: usize) -> Self {
        self.max_output = bytes;
        self
    }

    /// Fails the call when git writes anything to stderr, even if it exits
    /// with success: some git commands report a problem (e.g. an object they
    /// couldn't read) and carry on with part of the result.
    /// Exit codes that count as success, for a command that also answers
    /// with its exit code (e.g. `check-ignore`: 1 when nothing matched).
    pub(crate) fn success_codes(mut self, codes: &'static [i32]) -> Self {
        self.success_codes = codes;
        self
    }

    pub(crate) fn fail_on_stderr(mut self) -> Self {
        self.fail_on_stderr = Some(|_| false);
        self
    }

    /// Like [`Git::fail_on_stderr`], but stderr lines that `harmless`
    /// accepts don't fail the call.
    pub(crate) fn fail_on_stderr_except(mut self, harmless: fn(&str) -> bool) -> Self {
        self.fail_on_stderr = Some(harmless);
        self
    }

    /// True when the call names its git folder, or needs none.
    fn has_git_dir(&self) -> bool {
        let needs_none = matches!(
            self.args.first().and_then(|a| a.to_str()),
            Some("--version" | "init")
        );
        needs_none || self.env.iter().any(|(key, _)| key == "GIT_DIR")
    }

    fn command(&self) -> Result<Command, String> {
        if !self.has_git_dir() {
            return Err(format!(
                "git {}: refused, no private git folder given (git would read the repository's config)",
                self.name()
            ));
        }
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
        cmd.env("GIT_ALLOW_PROTOCOL", allowed_protocol());
        for (key, value) in &self.env {
            cmd.env(key, value);
        }
        // `--no-lazy-fetch` also makes an older git fail loudly (unknown
        // option) instead of fetching.
        cmd.arg("--no-pager")
            .arg("--no-lazy-fetch")
            .arg("--no-replace-objects")
            .arg("-C")
            .arg(&self.dir);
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
        let now = Instant::now();
        let deadline = match self.deadline {
            Some(shared) => shared.min(now + self.timeout),
            None => now + self.timeout,
        };
        // Never past the deadline of the request this call is part of.
        let deadline = super::request::deadline_or(deadline);
        let allowed = deadline.saturating_duration_since(now);
        let timed_out = || format!("git {name} timed out after {}s", allowed.as_secs_f32());
        if allowed.is_zero() {
            return Err(timed_out());
        }
        let mut cmd = self.command()?;
        #[cfg(test)]
        GIT_CALLS.with_borrow_mut(|calls| {
            if let Some(calls) = calls {
                calls.push(GitCall {
                    dir: self.dir.clone(),
                    args: self.args.clone(),
                    git_dir: self
                        .env
                        .iter()
                        .rev()
                        .find(|(key, _)| key == "GIT_DIR")
                        .map(|(_, value)| value.clone()),
                });
            }
        });
        cmd.stdin(if self.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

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

        // Git is not reaped until the end (see `has_exited`): its pid, which
        // is also its process group id, can't be reused meanwhile, so a kill
        // of the group never hits an unrelated process.
        let mut pause = Duration::from_millis(1);
        loop {
            match has_exited(&mut child) {
                Ok(true) => break,
                Ok(false) => {}
                // Git's state is unknown (e.g. someone else reaped it): its
                // pid may already belong to another process, so nothing is
                // signalled.
                Err(e) => return Err(format!("git {name}: {e}")),
            }
            if Instant::now() >= deadline {
                kill(child);
                return Err(timed_out());
            }
            thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(50));
        }

        // A child of git could keep the pipes open after git exits: the
        // same deadline applies to collecting the output.
        let collect = |rx: &Receiver<Output>| {
            rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        };
        let (Ok(stdout), Ok(stderr)) = (collect(&stdout), collect(&stderr)) else {
            kill(child);
            return Err(timed_out());
        };
        // Git has exited: this only collects its status.
        let status = child.wait().map_err(|e| format!("git {name}: {e}"))?;
        if stdout.truncated || stderr.truncated {
            return Err(format!(
                "git {name}: output larger than {} bytes",
                self.max_output
            ));
        }
        let complained = self.fail_on_stderr.is_some_and(|harmless| {
            String::from_utf8_lossy(&stderr.bytes)
                .lines()
                .any(|line| !line.is_empty() && !harmless(line))
        });
        let succeeded = status
            .code()
            .is_some_and(|code| self.success_codes.contains(&code));
        if !succeeded || complained {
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

/// True once git has exited. On Unix, git is left unreaped (`WNOWAIT`): a
/// process that exited but wasn't reaped keeps its pid, so the pid can't
/// go to another process before `kill` or `wait` runs.
#[cfg(unix)]
fn has_exited(child: &mut Child) -> std::io::Result<bool> {
    let pid = libc::id_t::from(child.id());
    // SAFETY: an all-zero siginfo_t is valid; waitid only writes into it.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: plain system call on our own child, with a valid pointer.
        let rc = unsafe {
            libc::waitid(
                libc::P_PID,
                pid,
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if rc == 0 {
            break;
        }
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
    // With WNOHANG, si_pid stays 0 while the child is still running.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: waitid filled in a child-status siginfo_t.
    let exited_pid = unsafe { info.si_pid() };
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let exited_pid = info.si_pid;
    Ok(exited_pid != 0)
}

#[cfg(not(unix))]
fn has_exited(child: &mut Child) -> std::io::Result<bool> {
    child.try_wait().map(|status| status.is_some())
}

/// Kills git and, on Unix, every process in its group. Only call it while
/// git is known to be unreaped (running, or exited and seen by
/// `has_exited`): then the group id still belongs to git's group. Git is
/// reaped in the background, so a process stuck in the kernel can't hold
/// up the caller.
fn kill(mut child: Child) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: plain system call. The group id is git's own pid (set
        // with `process_group(0)`); git isn't reaped yet, so the id still
        // belongs to git's group and only git and its children are hit.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    thread::spawn(move || {
        let _ = child.wait();
    });
}

/// Returns the output of `git --version`, e.g. `git version 2.50.1`.
pub fn version() -> Result<String, String> {
    let out = Git::new(".").arg("--version").run()?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Fails with a clear message when the installed git is older than
/// [`MIN_GIT_VERSION`]. Only a success is remembered: after a failure
/// (e.g. git not installed yet, or a timeout), the next call checks again.
pub(crate) fn ensure_supported_git() -> Result<(), String> {
    static SUPPORTED: OnceLock<()> = OnceLock::new();
    check_supported_git(&SUPPORTED, version)
}

/// [`ensure_supported_git`] with the cache and the version probe passed in.
pub(crate) fn check_supported_git(
    supported: &OnceLock<()>,
    probe: impl FnOnce() -> Result<String, String>,
) -> Result<(), String> {
    if supported.get().is_some() {
        return Ok(());
    }
    let v = probe()?;
    let (major, minor) = MIN_GIT_VERSION;
    match parse_version(&v) {
        Some(found) if found >= MIN_GIT_VERSION => {
            let _ = supported.set(());
            Ok(())
        }
        _ => Err(format!(
            "ClueDiff needs git {major}.{minor} or newer; found: {v}"
        )),
    }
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
