//! Helpers for the processes ClueDiff starts: git (see `git/runner.rs`)
//! and the agent of "ask why" (see `ask/agent.rs`). Both start their child
//! with [`spawn`], read its output up to a cap, wait for it without reaping
//! it, and kill it with every process it started at a deadline.
//!
//! What holds a child and the processes it starts together:
//!
//! - Unix: a process group of its own; [`kill_group`] signals the group. A
//!   process that leaves it (e.g. a daemon that calls `setsid`) is out of
//!   reach.
//! - Windows (no process groups): a job object. The child starts suspended,
//!   goes into the job, and only then runs, so every process it starts as its
//!   own child is in the job too and can't leave it (the job doesn't allow
//!   breakaway); one it has a system service start (e.g. the Task Scheduler)
//!   is not. [`kill_group`] ends the job's processes; closing the job's last
//!   handle ends them too (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), so nothing
//!   in the job outlives its [`Process`], even after a normal exit or a crash
//!   of ClueDiff. One gap: a crash between the start and the assignment (a
//!   few system calls) leaves the child suspended, never running. Starting
//!   the child straight in the job (`PROC_THREAD_ATTRIBUTE_JOB_LIST`) would
//!   close it, but needs `CommandExt::raw_attribute`, not stable Rust yet.
//!   The child starts without a console window (`CREATE_NO_WINDOW`): the app
//!   has none to share (`windows_subsystem`). A process it starts can still
//!   open one of its own.

use std::io::Read;
use std::process::{Child, Command};
use std::sync::mpsc::{self, Receiver};
use std::thread;

/// A child ClueDiff started with [`spawn`], held together with the
/// processes it starts.
pub(crate) struct Process {
    pub(crate) child: Child,
    /// Dropped after `child` (fields drop in order): closing it ends
    /// whatever is left in the job. [`kill`] closes it before the child is
    /// reaped, once every process in it was ended.
    #[cfg(windows)]
    job: windows::Job,
}

/// Starts `cmd` as a [`Process`]: in a process group of its own on Unix, in
/// a job object of its own on Windows. On Windows, a child that can't be
/// put in its job is killed before it runs, and the error returned.
pub(crate) fn spawn(cmd: &mut Command) -> std::io::Result<Process> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        Ok(Process {
            child: cmd.spawn()?,
        })
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
        let job = windows::Job::new()?;
        cmd.creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
        let process = Process {
            child: cmd.spawn()?,
            job,
        };
        match process
            .job
            .assign(&process.child)
            .and_then(|()| windows::resume(&process.child))
        {
            Ok(()) => Ok(process),
            Err(e) => {
                kill(process);
                Err(e)
            }
        }
    }
}

/// What a child wrote to one of its pipes, up to the cap.
pub(crate) struct Output {
    pub(crate) bytes: Vec<u8>,
    /// More than the cap was available; the rest was not read.
    pub(crate) truncated: bool,
}

/// Reads up to `cap` bytes in a thread. Past the cap it stops reading and
/// closes the pipe, so the child gets an error instead of blocking.
pub(crate) fn read_capped_in_thread<R: Read + Send + 'static>(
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

/// How a program [`finish`] ran ended, and what it wrote.
#[cfg(unfinished)]
#[derive(Debug)]
pub(crate) struct Finished {
    /// `None` when a signal ended it.
    pub(crate) code: Option<i32>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
}

/// Runs `cmd` with nothing on its standard input, for `limit` at most, and
/// returns what it wrote: up to `cap` bytes per pipe, more is an error. At
/// the limit it is killed with every process it started; whatever it left
/// behind ends with it. The same as soon as `stop` is true; it isn't started
/// if that is so already. `name` is the program's, for the errors.
#[cfg(unfinished)]
pub(crate) fn finish(
    cmd: &mut Command,
    name: &str,
    limit: std::time::Duration,
    cap: usize,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Finished, String> {
    use std::process::Stdio;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + limit;
    let stopped = || format!("{name} was stopped.");
    if stop.load(Ordering::SeqCst) {
        return Err(stopped());
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut process = spawn(cmd).map_err(|e| format!("Couldn't start {name}: {e}"))?;
    let stdout = read_capped_in_thread(process.child.stdout.take(), cap);
    let stderr = read_capped_in_thread(process.child.stderr.take(), cap);
    let too_long = || format!("{name} took over {} s and was stopped.", limit.as_secs());
    let mut pause = Duration::from_millis(1);
    loop {
        match has_exited(&mut process) {
            Ok(true) => break,
            Ok(false) => {}
            // Its state is unknown: nothing is signalled (see `kill`).
            Err(e) => return Err(format!("{name}: {e}")),
        }
        if stop.load(Ordering::SeqCst) {
            kill(process);
            return Err(stopped());
        }
        if Instant::now() >= deadline {
            kill(process);
            return Err(too_long());
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    }
    // While the unreaped child still holds its group's id: a process it left
    // can't keep its output open and the reading below waiting.
    kill_group(&process);
    let read =
        |rx: &Receiver<Output>| rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    let (Ok(stdout), Ok(stderr)) = (read(&stdout), read(&stderr)) else {
        kill(process);
        return Err(too_long());
    };
    let status = process.child.wait().map_err(|e| format!("{name}: {e}"))?;
    if stdout.truncated || stderr.truncated {
        return Err(format!(
            "{name}'s answer is larger than {} MiB",
            cap / (1024 * 1024)
        ));
    }
    Ok(Finished {
        code: status.code(),
        stdout: stdout.bytes,
        stderr: stderr.bytes,
    })
}

/// True once the child has exited. On Unix, it is left unreaped
/// (`WNOWAIT`): a process that exited but wasn't reaped keeps its pid, so
/// the pid can't go to another process before `kill` or `wait` runs.
#[cfg(unix)]
pub(crate) fn has_exited(process: &mut Process) -> std::io::Result<bool> {
    let pid = libc::id_t::from(process.child.id());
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

/// True once the child has exited. Windows keeps the process's id for as
/// long as its handle, which `Child` holds, is open.
#[cfg(not(unix))]
pub(crate) fn has_exited(process: &mut Process) -> std::io::Result<bool> {
    process.child.try_wait().map(|status| status.is_some())
}

/// Kills the child and every process it started (see [`kill_group`]). Only
/// call it while the child is known to be unreaped (running, or exited and
/// seen by [`has_exited`]): then on Unix the group id still belongs to its
/// group. The child is reaped in the background, so a process stuck in the
/// kernel can't hold up the caller.
pub(crate) fn kill(mut process: Process) {
    kill_group(&process);
    let _ = process.child.kill();
    thread::spawn(move || {
        let _ = process.child.wait();
    });
}

/// Kills every process the child started, and the child: its process group
/// on Unix, its job on Windows. Leaves the child to its caller: for a child
/// that has exited and may have left processes of its own behind. Like
/// [`kill`], only while the child is unreaped.
pub(crate) fn kill_group(process: &Process) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(process.child.id()) {
        // SAFETY: plain system call. The group id is the child's own pid
        // (set with `process_group(0)`); the child isn't reaped yet, so the
        // id still belongs to its group and only it and its children are hit.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    process.job.terminate();
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::ChildExt;
    use std::process::Child;
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::ResumeThread;

    /// An unnamed job object whose processes end when it is closed.
    pub(super) struct Job(OwnedHandle);

    /// Takes ownership of a handle a call returned, or its error.
    fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a valid handle that nothing else owns.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    impl Job {
        pub(super) fn new() -> io::Result<Self> {
            // SAFETY: no security attributes (the default) and no name.
            let job = Job(owned(unsafe {
                CreateJobObjectW(std::ptr::null(), std::ptr::null())
            })?);
            // SAFETY: an all-zero limit structure is valid: no limits.
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            // Only this flag: without JOB_OBJECT_LIMIT_BREAKAWAY_OK no process
            // in the job can start one outside it.
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: a job handle we own, and a pointer to a structure of
            // the size passed, of the class named.
            let set = unsafe {
                SetInformationJobObject(
                    job.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if set == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }

        /// Puts the (suspended) child in the job.
        pub(super) fn assign(&self, child: &Child) -> io::Result<()> {
            // SAFETY: two handles we own, open for the whole call.
            let done =
                unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) };
            if done == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// Ends every process in the job. Best effort: a job whose processes
        /// have all ended already has nothing to end.
        pub(super) fn terminate(&self) {
            // SAFETY: a job handle we own.
            unsafe {
                TerminateJobObject(self.0.as_raw_handle(), 1);
            }
        }
    }

    /// Lets a child started suspended run, through the handle of its first
    /// (and, while suspended, only) thread, which `Child` keeps.
    pub(super) fn resume(child: &Child) -> io::Result<()> {
        // SAFETY: a thread handle `Child` owns, open for the whole call.
        if unsafe { ResumeThread(child.main_thread_handle().as_raw_handle()) } == u32::MAX {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(all(test, unix, unfinished))]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    fn sh(script: &str, limit: Duration, cap: usize) -> Result<Finished, String> {
        finish(
            Command::new("/bin/sh").args(["-c", script]),
            "the script",
            limit,
            cap,
            &AtomicBool::new(false),
        )
    }

    #[test]
    fn finish_stops_when_told_to() {
        let start = Instant::now();
        let stop = Arc::new(AtomicBool::new(false));
        let later = Arc::clone(&stop);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            later.store(true, Ordering::Relaxed);
        });
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "sleep 30"]);
        let limit = Duration::from_secs(20);
        let stopped = finish(&mut cmd, "the script", limit, 99, &stop).unwrap_err();
        assert_eq!(stopped, "the script was stopped.");
        assert!(start.elapsed() < Duration::from_secs(15));
        // Already told to: never started, or this would say it can't be.
        let mut cmd = Command::new("/nowhere/script");
        let stopped = finish(&mut cmd, "the script", limit, 99, &stop).unwrap_err();
        assert_eq!(stopped, "the script was stopped.");
    }

    #[test]
    fn finish_returns_both_outputs_and_the_code() {
        let done = sh(
            "echo out; echo err >&2; exit 4",
            Duration::from_secs(20),
            99,
        )
        .unwrap();
        assert_eq!(done.code, Some(4));
        assert_eq!(
            (&done.stdout[..], &done.stderr[..]),
            (&b"out\n"[..], &b"err\n"[..])
        );
    }

    #[test]
    fn finish_stops_at_the_limit_and_the_cap() {
        let start = Instant::now();
        let late = sh("sleep 30", Duration::from_millis(200), 99).unwrap_err();
        assert!(late.contains("was stopped"), "{late}");
        // A child left behind with the output open doesn't keep it waiting.
        let left = sh("sleep 30 & echo done", Duration::from_secs(20), 99).unwrap();
        assert_eq!(left.stdout, b"done\n");
        assert!(start.elapsed() < Duration::from_secs(15));

        let large = sh("head -c 200 /dev/zero", Duration::from_secs(20), 99).unwrap_err();
        assert!(large.contains("larger than"), "{large}");
    }
}
