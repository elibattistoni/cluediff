//! Read-only access to git through the `git` command.
//!
//! Whylens never writes to a repository. Careful: some git commands that
//! look read-only are not. Plain `git diff` and `git status` can rewrite
//! `.git/index`, and a repo's own config (e.g. `core.fsmonitor`, external
//! diff, textconv) can make git run programs. Any command that touches a
//! repository must go through a hardened runner that disables these, with
//! a timeout (to be added with the git comparison core, before the first
//! repository command). `--version` touches no repository.

use std::process::Command;

/// Returns the output of `git --version`, e.g. `git version 2.50.1`.
pub fn version() -> Result<String, String> {
    let output = Command::new("git")
        .arg("--version")
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "git --version failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_reports_git() {
        let v = version().expect("git should be installed");
        assert!(v.starts_with("git version "), "unexpected output: {v}");
    }
}
