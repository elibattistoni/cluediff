//! Helpers for the processes ClueDiff starts: git (see `git/runner.rs`)
//! and the agent of "ask why" (see `ask/agent.rs`). Both start their child
//! in a process group of its own, read its output up to a cap, wait for it
//! without reaping it, and kill the whole group at a deadline.

use std::io::Read;
use std::process::Child;
use std::sync::mpsc::{self, Receiver};
use std::thread;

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
pub(crate) fn has_exited(child: &mut Child) -> std::io::Result<bool> {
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
pub(crate) fn has_exited(child: &mut Child) -> std::io::Result<bool> {
    child.try_wait().map(|status| status.is_some())
}

/// Kills the child and, on Unix, every process in its group. Only call it
/// while the child is known to be unreaped (running, or exited and seen by
/// [`has_exited`]): then the group id still belongs to its group. The child
/// is reaped in the background, so a process stuck in the kernel can't hold
/// up the caller.
pub(crate) fn kill(mut child: Child) {
    kill_group(&child);
    let _ = child.kill();
    thread::spawn(move || {
        let _ = child.wait();
    });
}

/// Kills every process in the child's group (on Unix; nothing elsewhere)
/// and leaves the child to its caller: for a child that has exited and may
/// have left processes of its own behind. Like [`kill`], only while the
/// child is unreaped.
pub(crate) fn kill_group(child: &Child) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: plain system call. The group id is the child's own pid
        // (set with `process_group(0)`); the child isn't reaped yet, so the
        // id still belongs to its group and only it and its children are hit.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    let _ = child;
}
