//! "Use with Claude Code" (Notion CD-399): installs ClueDiff's Claude Code
//! plugin (`claude-code-plugin/`: the button above the prompt and the
//! "open in ClueDiff" skill) with the user's own Claude Code.
//!
//! - The page first shows what is installed ([`SKILL`], what the button
//!   runs, [`commands`]); the app installs only after the user says yes there.
//! - From the public repository at the tag of this app's version
//!   ([`marketplace_source`]): what is installed is the code of the app's
//!   own release, never whatever is on `main`.
//! - Only fixed commands, with no text from a repository or the page.
//! - The user's Claude Code, found as for Ask why ([`Agent::find`]); with
//!   their sign-in and settings, as they would run it themselves, but in an
//!   empty folder, so no project's settings take part. HTTPS, so a missing
//!   SSH key doesn't matter (`CLAUDE_CODE_PLUGIN_PREFER_HTTPS`).

use crate::ask::agent::Agent;
use crate::git::{ASK_PREFIX, TempDir, private_dir};
use crate::process::{has_exited, kill, kill_group, read_capped_in_thread, spawn};
use serde::Deserialize;
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// The plugin, as Claude Code names it: `<plugin>@<marketplace>`, from
/// `claude-code-plugin/.claude-plugin/plugin.json` and
/// `.claude-plugin/marketplace.json`.
pub const PLUGIN_ID: &str = "open-in-cluediff@cluediff";

/// The public repository that is the plugin's marketplace.
const REPOSITORY: &str = "elibattistoni/cluediff";

/// The skill the plugin ships, as shown before installing.
pub const SKILL: &str = include_str!("../../claude-code-plugin/skills/open-in-cluediff/SKILL.md");

/// How long one `claude plugin` command may take (it clones the repository).
const LIMIT: Duration = Duration::from_secs(120);
/// Maximum bytes read from a command's output.
const MAX_OUTPUT: usize = 1024 * 1024;
/// The `PATH` of the commands: the system's, as for Ask why; git is in it.
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// The marketplace to add: the repository at this app version's tag.
pub fn marketplace_source(version: &str) -> String {
    format!("{REPOSITORY}#v{version}")
}

/// The commands that install the plugin, after `claude`.
pub fn commands(version: &str) -> [Vec<String>; 2] {
    let words = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    let mut add = words(&["plugin", "marketplace", "add"]);
    add.push(marketplace_source(version));
    add.extend(words(&["--scope", "user"]));
    [
        add,
        words(&["plugin", "install", PLUGIN_ID, "--scope", "user"]),
    ]
}

/// Whether the plugin is installed for the user, and turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    /// Not at user scope (a project's own install doesn't count: it isn't
    /// there outside that project).
    Missing,
    On,
    /// Installed for the user, but turned off.
    Off,
}

/// Whether the plugin is installed for the user, from `claude plugin list
/// --json`.
pub fn installed(agent: &Agent) -> Result<Listed, String> {
    let out = run(agent, &["plugin", "list", "--json"])?;
    is_listed(&out)
}

/// Whether `claude plugin list --json`'s output holds the plugin. The
/// JSON is an array printed over many lines (Claude Code 2.1.x); it starts
/// at the first line that opens it, so a line logged before it is skipped.
fn is_listed(out: &str) -> Result<Listed, String> {
    #[derive(Deserialize)]
    struct Entry {
        id: String,
        // Older versions may leave them out: then user scope, turned on.
        scope: Option<String>,
        enabled: Option<bool>,
    }
    let start = out
        .lines()
        .position(|line| line.trim_start().starts_with('['))
        .map(|at| out.lines().skip(at).collect::<Vec<_>>().join("\n"));
    let Some(json) = start else {
        return if out.trim().is_empty() {
            Ok(Listed::Missing)
        } else {
            Err("Couldn't read Claude Code's list of plugins.".to_owned())
        };
    };
    let entries: Vec<Entry> = serde_json::from_str(&json)
        .map_err(|_| "Couldn't read Claude Code's list of plugins.".to_owned())?;
    let mine = entries
        .iter()
        .find(|entry| entry.id == PLUGIN_ID && entry.scope.as_deref().unwrap_or("user") == "user");
    Ok(match mine {
        None => Listed::Missing,
        Some(entry) if entry.enabled == Some(false) => Listed::Off,
        Some(_) => Listed::On,
    })
}

/// Installs the plugin: adds the marketplace, then the plugin.
pub fn install(agent: &Agent, version: &str) -> Result<(), String> {
    for command in commands(version) {
        let words: Vec<&str> = command.iter().map(String::as_str).collect();
        run(agent, &words)?;
    }
    Ok(())
}

/// Runs `claude <args>` and returns its standard output; its own message
/// as the error when it fails.
fn run(agent: &Agent, args: &[&str]) -> Result<String, String> {
    let shown = format!("claude {}", args.join(" "));
    // Empty and private, deleted afterwards: no project settings in it.
    let folder = TempDir::new_in(&private_dir()?, ASK_PREFIX)
        .map_err(|e| format!("temporary folder: {e}"))?;
    let mut cmd = Command::new(&agent.program);
    cmd.args(args)
        .current_dir(folder.path())
        .env_clear()
        .env("HOME", &agent.home)
        .env("PATH", PATH)
        .env("CLAUDE_CODE_PLUGIN_PREFER_HTTPS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in ["USER", "LOGNAME"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    let mut process = spawn(&mut cmd).map_err(|e| format!("Couldn't start {shown}: {e}"))?;
    let stdout = read_capped_in_thread(process.child.stdout.take(), MAX_OUTPUT);
    let stderr = read_capped_in_thread(process.child.stderr.take(), MAX_OUTPUT);
    let deadline = Instant::now() + LIMIT;
    loop {
        match has_exited(&mut process) {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => return Err(format!("{shown}: {e}")),
        }
        if Instant::now() >= deadline {
            kill(process);
            return Err(format!(
                "{shown} took over {} s and was stopped.",
                LIMIT.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // Whatever it left behind ends with it, while the unreaped process still
    // holds its group's id (see `crate::process`): a helper still holding
    // its output open can't keep the reading below waiting.
    kill_group(&process);
    let text = |rx: Receiver<crate::process::Output>| {
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map(|out| String::from_utf8_lossy(&out.bytes).into_owned())
    };
    let (out, err) = (text(stdout), text(stderr));
    let (Ok(out), Ok(err)) = (out, err) else {
        kill(process);
        return Err(format!("{shown}: its output couldn't be read."));
    };
    let status = process.child.wait().map_err(|e| format!("{shown}: {e}"))?;
    if !status.success() {
        let message = if err.trim().is_empty() {
            out.trim()
        } else {
            err.trim()
        };
        return Err(format!("{shown} failed: {}", shortened(message)));
    }
    Ok(out)
}

/// Long messages are cut for the panel.
fn shortened(text: &str) -> String {
    const MAX: usize = 600;
    match text.char_indices().nth(MAX) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    #[test]
    fn installs_from_the_tag_of_the_apps_version() {
        assert_eq!(marketplace_source("1.0.0"), "elibattistoni/cluediff#v1.0.0");
        let [add, install] = commands("1.0.0");
        assert_eq!(
            add,
            [
                "plugin",
                "marketplace",
                "add",
                "elibattistoni/cluediff#v1.0.0",
                "--scope",
                "user"
            ]
        );
        assert_eq!(install, ["plugin", "install", PLUGIN_ID, "--scope", "user"]);
    }

    /// The plugin id must match the plugin's and the marketplace's names.
    #[test]
    fn the_plugin_id_matches_the_repositorys_manifests() {
        let plugin: serde_json::Value = serde_json::from_str(include_str!(
            "../../claude-code-plugin/.claude-plugin/plugin.json"
        ))
        .unwrap();
        let marketplace: serde_json::Value =
            serde_json::from_str(include_str!("../../.claude-plugin/marketplace.json")).unwrap();
        assert_eq!(
            format!(
                "{}@{}",
                plugin["name"].as_str().unwrap(),
                marketplace["name"].as_str().unwrap()
            ),
            PLUGIN_ID
        );
    }

    #[test]
    fn reads_whether_the_plugin_is_listed() {
        // As Claude Code prints it: one array over many lines.
        let listed = "[\n  {\n    \"id\": \"other@x\",\n    \"scope\": \"user\"\n  },\n  \
                      {\n    \"id\": \"open-in-cluediff@cluediff\"\n  }\n]\n";
        assert_eq!(is_listed(listed), Ok(Listed::On));
        assert_eq!(is_listed(r#"[{"id":"other@x"}]"#), Ok(Listed::Missing));
        assert_eq!(is_listed("[]"), Ok(Listed::Missing));
        assert_eq!(is_listed(""), Ok(Listed::Missing));
        // A line logged before the JSON is skipped.
        assert_eq!(
            is_listed("Loading…\n[\n  {\"id\":\"open-in-cluediff@cluediff\"}\n]\n"),
            Ok(Listed::On)
        );
        // Claude Code's own fields: turned off, or only a project's.
        let entry = |scope: &str, enabled: bool| {
            format!(
                r#"[{{"id":"open-in-cluediff@cluediff","scope":"{scope}","enabled":{enabled}}}]"#
            )
        };
        assert_eq!(is_listed(&entry("user", true)), Ok(Listed::On));
        assert_eq!(is_listed(&entry("user", false)), Ok(Listed::Off));
        assert_eq!(is_listed(&entry("project", true)), Ok(Listed::Missing));
        assert!(is_listed("not json").is_err());
        assert!(is_listed("[ not json").is_err());
    }

    /// A fake `claude` that runs `body` (sh) in a folder of its own.
    fn fake(body: &str) -> (TempDir, Agent) {
        let dir = TempDir::new_in(&std::env::temp_dir(), "cluediff-plugin").unwrap();
        let program = dir.path().join("claude");
        fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let agent = Agent {
            kind: crate::ask::AgentKind::Claude,
            program,
            home: dir.path().to_owned(),
        };
        (dir, agent)
    }

    fn seen(dir: &Path) -> String {
        fs::read_to_string(dir.join("seen")).unwrap_or_default()
    }

    #[test]
    fn runs_the_commands_in_order_over_https_without_the_apps_environment() {
        let (dir, agent) = fake(
            r#"printf '%s|%s|%s|%s\n' "$*" "$CLAUDE_CODE_PLUGIN_PREFER_HTTPS" "$ANTHROPIC_API_KEY" "$PWD" >> "$HOME/seen""#,
        );
        install(&agent, "1.0.0").unwrap();
        let seen = seen(dir.path());
        let lines: Vec<&str> = seen.lines().collect();
        assert_eq!(lines.len(), 2, "{seen}");
        assert!(
            lines[0].starts_with(
                "plugin marketplace add elibattistoni/cluediff#v1.0.0 --scope user|1||"
            ),
            "{seen}"
        );
        assert!(
            lines[1].starts_with("plugin install open-in-cluediff@cluediff --scope user|1||"),
            "{seen}"
        );
        // Not in the app's folder: an empty one of its own.
        let folder = lines[0].rsplit('|').next().unwrap();
        assert_ne!(Path::new(folder), std::env::current_dir().unwrap());
    }

    #[test]
    fn a_failing_command_stops_the_install_with_its_message() {
        let (dir, agent) = fake(
            r#"echo "$*" >> "$HOME/seen"
            echo "Marketplace not found at ref v9.9.9" >&2
            exit 1"#,
        );
        let error = install(&agent, "9.9.9").unwrap_err();
        assert!(error.contains("claude plugin marketplace add"), "{error}");
        assert!(error.contains("not found at ref v9.9.9"), "{error}");
        assert_eq!(
            seen(dir.path()).lines().count(),
            1,
            "the install didn't run"
        );
    }

    #[test]
    fn reads_the_installed_state_from_the_list() {
        let (_dir, agent) = fake(r#"echo '[{"id":"open-in-cluediff@cluediff"}]'"#);
        assert_eq!(installed(&agent), Ok(Listed::On));
        let (_dir, agent) = fake("echo '[]'");
        assert_eq!(installed(&agent), Ok(Listed::Missing));
    }

    #[test]
    fn a_helper_left_running_doesnt_hold_up_the_answer() {
        // The helper keeps the output open long after `claude` exits.
        let (_dir, agent) = fake("sleep 60 &\necho '[]'");
        let started = Instant::now();
        assert_eq!(installed(&agent), Ok(Listed::Missing));
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_long_message_is_cut() {
        let long = "x".repeat(700);
        assert_eq!(shortened(&long).chars().count(), 601);
        assert_eq!(shortened("short"), "short");
    }
}
