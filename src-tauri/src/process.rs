//! Helpers for the processes ClueDiff starts: git (see `git/runner.rs`)
//! and the agent of "ask why" (see `ask/agent.rs`). Both start their child
//! with [`spawn`], read its output up to a cap, wait for it without reaping
//! it, and kill it with every process it started at a deadline.
//!
//! What holds a child and the processes it starts together:
//!
//! - Unix: a process group of its own; [`kill_group`] signals the group.
//! - Windows (no process groups): a job object. The child starts suspended,
//!   goes into the job, and only then runs, so every process it starts is in
//!   the job too and can't leave it (the job doesn't allow breakaway).
//!   [`kill_group`] ends the job's processes; closing the job's last handle
//!   ends them too (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), so nothing the
//!   child started outlives its [`Process`], even after a normal exit or a
//!   crash of ClueDiff. (Starting the child straight in the job,
//!   `PROC_THREAD_ATTRIBUTE_JOB_LIST`, needs `CommandExt::raw_attribute`,
//!   not stable Rust yet.) Children start without a console window
//!   (`CREATE_NO_WINDOW`): the app has none to share (`windows_subsystem`).

use std::io::Read;
use std::process::{Child, Command};
use std::sync::mpsc::{self, Receiver};
use std::thread;

/// A child ClueDiff started with [`spawn`], held together with the
/// processes it starts.
pub(crate) struct Process {
    pub(crate) child: Child,
    /// Closed last, after `child` (fields drop in order): closing it ends
    /// whatever the child left running.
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
    use std::process::Child;
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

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

    /// Lets a child started suspended run. std doesn't keep the handle of
    /// its first thread, so the thread is found by its process id: still
    /// the child's, since `Child` holds the process's handle open. A
    /// suspended process has no other thread, and resuming a thread that
    /// isn't suspended does nothing.
    pub(super) fn resume(child: &Child) -> io::Result<()> {
        let pid = child.id();
        // SAFETY: plain call; with TH32CS_SNAPTHREAD the process id is
        // ignored and every thread of the system is listed.
        let snapshot = owned(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) })?;
        // SAFETY: an all-zero THREADENTRY32 is valid; dwSize is set below.
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut resumed = 0;
        // SAFETY: a snapshot handle we own and an entry of the size given.
        let mut more = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                // SAFETY: plain call; the handle is owned and closed below.
                let thread =
                    owned(unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) })?;
                // SAFETY: a thread handle we own, opened for resuming.
                if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
                    return Err(io::Error::last_os_error());
                }
                resumed += 1;
            }
            // SAFETY: as for Thread32First.
            more = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } != 0;
        }
        if resumed == 0 {
            return Err(io::Error::other(format!(
                "the new process {pid} has no thread to start"
            )));
        }
        Ok(())
    }
}
