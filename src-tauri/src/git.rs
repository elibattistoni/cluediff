//! Read-only access to git through the `git` command.
//!
//! Whylens never writes to a repository: functions here may only run git
//! commands that read (e.g. `--version`, `show`, `diff`, `rev-parse`).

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
