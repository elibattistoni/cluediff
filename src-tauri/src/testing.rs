//! Helpers shared by the tests.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `body` to `path` as an executable script (mode 755), for a test
/// that then runs it (a fake `git`, `claude` or `codex`).
///
/// Use this, not `fs::write` and `set_permissions`, for every script a test
/// runs. On Linux, starting a program fails with "Text file busy" (ETXTBSY)
/// while any process holds it open for writing. The tests run in threads of
/// one process: if another test starts a process while this one holds the
/// file open, the new process gets a copy of that handle until it has
/// started, and running the script can fail at that moment (CD-374,
/// rust-lang/rust#114554). So the file is written by a `sh` of its own,
/// which has exited when this returns: the test process never opens the
/// script for writing, and nothing it starts can inherit such a handle.
/// Pants does the same for the same reason (its "sandboxer").
pub fn write_script(path: &Path, body: &str) {
    let mut writer = Command::new("/bin/sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("start sh to write a script");
    writer
        .stdin
        .take()
        .unwrap()
        .write_all(body.as_bytes())
        .expect("send the script to sh");
    let status = writer.wait().expect("wait for sh to write the script");
    assert!(status.success(), "couldn't write {}", path.display());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TempDir;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn writes_an_executable_script_that_runs() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-testing").unwrap();
        let script = dir.path().join("hello");
        write_script(&script, "#!/bin/sh\necho hello \"$1\"\n");
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        let out = Command::new(&script).arg("there").output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "hello there\n");
        // Writing again replaces the script.
        write_script(&script, "#!/bin/sh\necho bye\n");
        let out = Command::new(&script).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "bye\n");
    }
}
