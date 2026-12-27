//! The two plugins share one skill, marketplace name and id. Show the
//! commands before installing, then run those exact arguments with the
//! user's agent in an empty private folder. No project settings or shell.
//! Each marketplace is pinned to the running app's release tag.

use crate::ask::AgentKind;
use crate::ask::agent::{Agent, NO_STATISTICS};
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

/// The marketplace's name in `.claude-plugin/marketplace.json`.
const MARKETPLACE: &str = "cluediff";

/// The public repository that is the plugin's marketplace.
const REPOSITORY: &str = "elibattistoni/cluediff";

/// The skill the plugin ships, as shown before installing.
pub const SKILL: &str = include_str!("../../claude-code-plugin/skills/open-in-cluediff/SKILL.md");

/// How long one command of an install may take (it clones the repository).
const INSTALL_LIMIT: Duration = Duration::from_secs(120);
/// How long `plugin list` may take: it only reads settings (0.6 s with
/// Claude Code), and the panel waits for it. An agent that hangs must not
/// keep its step waiting as long as an install (CD-421).
const LIST_LIMIT: Duration = Duration::from_secs(10);
/// Maximum bytes read from a command's output.
const MAX_OUTPUT: usize = 1024 * 1024;
/// The `PATH` of the commands: the system's, as for Ask why; git is in it.
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// The marketplace to add: the repository at this app version's tag.
pub fn marketplace_source(version: &str) -> String {
    format!("{REPOSITORY}#v{version}")
}

/// After the program name. No arguments come from the webview.
pub fn commands(kind: AgentKind, version: &str) -> [Vec<String>; 2] {
    let words = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    let mut add = words(&["plugin", "marketplace", "add"]);
    if kind == AgentKind::Codex {
        add.extend([
            format!("https://github.com/{REPOSITORY}.git"),
            "--ref".into(),
            format!("v{version}"),
        ]);
        return [add, words(&["plugin", "add", PLUGIN_ID])];
    }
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

/// Whether the plugin is installed for the user.
pub fn installed(agent: &Agent) -> Result<Listed, String> {
    installed_within(agent, LIST_LIMIT)
}

fn installed_within(agent: &Agent, limit: Duration) -> Result<Listed, String> {
    // Codex is asked about this marketplace only: without the filter it can
    // download its online plugin catalog first, past `LIST_LIMIT` (CD-472).
    let list: &[&str] = match agent.kind {
        AgentKind::Codex => &["plugin", "list", "--marketplace", MARKETPLACE, "--json"],
        AgentKind::Claude => &["plugin", "list", "--json"],
    };
    let out = run(agent, list, limit).map_err(|failed| match failed {
        Failed::TooLong(_) => format!(
            "{} didn't answer within {} s. ClueDiff checks again when you come back to this panel.",
            agent.kind.name(),
            limit.as_secs()
        ),
        Failed::Other(error) => error,
    })?;
    match agent.kind {
        AgentKind::Codex => codex_listed(&out),
        AgentKind::Claude => is_listed(&out),
    }
}

/// Codex returns an object. Only installed entries count, even if a
/// marketplace advertises a plugin with the same name.
fn codex_listed(out: &str) -> Result<Listed, String> {
    #[derive(Deserialize)]
    struct List {
        installed: Vec<Entry>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Entry {
        plugin_id: String,
        enabled: bool,
    }

    let list: List = serde_json::from_str(out)
        .map_err(|_| "Couldn't read Codex's list of plugins.".to_owned())?;
    Ok(
        match list.installed.iter().find(|e| e.plugin_id == PLUGIN_ID) {
            None => Listed::Missing,
            Some(entry) if entry.enabled => Listed::On,
            Some(_) => Listed::Off,
        },
    )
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
    for command in commands(agent.kind, version) {
        let words: Vec<&str> = command.iter().map(String::as_str).collect();
        run(agent, &words, INSTALL_LIMIT).map_err(|failed| match failed {
            Failed::TooLong(error) | Failed::Other(error) => error,
        })?;
    }
    Ok(())
}

/// Why a command gave no output to read, as a message for the panel.
enum Failed {
    /// Stopped at its limit.
    TooLong(String),
    Other(String),
}

impl From<String> for Failed {
    fn from(error: String) -> Self {
        Self::Other(error)
    }
}

/// Runs the agent, for `limit` at most, and returns its standard output.
/// Codex errors can quote settings, so keep its diagnostic output out of
/// the webview.
fn run(agent: &Agent, args: &[&str], limit: Duration) -> Result<String, Failed> {
    let shown = format!("{} {}", agent.kind.program(), args.join(" "));
    // Empty and private, deleted afterwards: no project settings in it.
    let folder = TempDir::new_in(&private_dir()?, ASK_PREFIX)
        .map_err(|e| format!("temporary folder: {e}"))?;
    let mut cmd = Command::new(&agent.program);
    cmd.args(args)
        .current_dir(folder.path())
        .env_clear()
        .env("HOME", &agent.home)
        .env("PATH", PATH)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if agent.kind == AgentKind::Claude {
        cmd.env("CLAUDE_CODE_PLUGIN_PREFER_HTTPS", "1");
        // As for Ask why: an opt-out in the user's shell startup file
        // doesn't reach the emptied environment (CD-483).
        cmd.envs(NO_STATISTICS);
    }
    for name in ["USER", "LOGNAME"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    let mut process = spawn(&mut cmd).map_err(|e| format!("Couldn't start {shown}: {e}"))?;
    let stdout = read_capped_in_thread(process.child.stdout.take(), MAX_OUTPUT);
    let stderr = read_capped_in_thread(process.child.stderr.take(), MAX_OUTPUT);
    let deadline = Instant::now() + limit;
    loop {
        match has_exited(&mut process) {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => return Err(format!("{shown}: {e}").into()),
        }
        if Instant::now() >= deadline {
            kill(process);
            return Err(Failed::TooLong(format!(
                "{shown} took over {} s and was stopped.",
                limit.as_secs()
            )));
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
        return Err(format!("{shown}: its output couldn't be read.").into());
    };
    let status = process.child.wait().map_err(|e| format!("{shown}: {e}"))?;
    if !status.success() {
        let message = if err.trim().is_empty() {
            out.trim()
        } else {
            err.trim()
        };
        if agent.kind == AgentKind::Codex {
            let reason = if message.contains("already added from a different source") {
                "A different cluediff marketplace is configured. Check its source in Codex before switching releases."
            } else if message.contains("config.toml") {
                "Check your Codex settings in ~/.codex/config.toml."
            } else if args.starts_with(&["plugin", "marketplace", "add"]) {
                "Check your connection and whether this release tag is published."
            } else {
                "Check your Codex version and run the command in Terminal for details."
            };
            return Err(format!("{shown} failed. {reason}").into());
        }
        return Err(format!("{shown} failed: {}", shortened(message)).into());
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
    use std::path::Path;

    #[test]
    fn installs_from_the_tag_of_the_apps_version() {
        assert_eq!(marketplace_source("1.0.0"), "elibattistoni/cluediff#v1.0.0");
        let [add, install] = commands(AgentKind::Claude, "1.0.0");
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
        assert_eq!(marketplace["name"], MARKETPLACE);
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
        crate::testing::write_script(&program, &format!("#!/bin/sh\n{body}\n"));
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

    /// Also when the user opted out only in their shell's startup file,
    /// which these commands never see (CD-483).
    #[test]
    fn claude_code_sends_no_statistics_about_itself() {
        let (dir, agent) = fake(
            r#"printf '%s|%s\n' "$DISABLE_TELEMETRY" "$DISABLE_ERROR_REPORTING" >> "$HOME/seen""#,
        );
        install(&agent, "1.0.0").unwrap();
        installed(&agent).unwrap();
        assert_eq!(seen(dir.path()), "1|1\n1|1\n1|1\n");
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
    fn an_agent_that_hangs_is_stopped_at_the_limit() {
        let (dir, mut agent) = fake("echo $$ > \"$HOME/seen\"\nsleep 60");
        agent.kind = AgentKind::Codex;
        let started = Instant::now();
        let error = installed_within(&agent, Duration::from_secs(1)).unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        assert!(
            error.starts_with("Codex didn't answer within 1 s."),
            "{error}"
        );
        // Stopped, not left behind. It's reaped in the background, so its
        // pid may still be there for a moment.
        let pid = seen(dir.path());
        assert!(!pid.trim().is_empty());
        let alive = || {
            Command::new("/bin/kill")
                .args(["-0", pid.trim()])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while alive() {
            assert!(Instant::now() < deadline, "{pid} is still running");
            std::thread::sleep(Duration::from_millis(20));
        }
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
    fn codex_installs_from_the_release_and_keeps_a_conflicting_marketplace() {
        let (dir, mut agent) = fake(r#"echo "$*" >> "$HOME/seen""#);
        agent.kind = AgentKind::Codex;
        install(&agent, "1.2.3").unwrap();
        assert_eq!(
            seen(dir.path()),
            "plugin marketplace add https://github.com/elibattistoni/cluediff.git --ref v1.2.3\nplugin add open-in-cluediff@cluediff\n"
        );
        let (dir, mut agent) = fake(
            r#"echo "$*" >> "$HOME/seen"; echo "already added from a different source" >&2; exit 1"#,
        );
        agent.kind = AgentKind::Codex;
        assert!(
            install(&agent, "1.2.3")
                .unwrap_err()
                .contains("different cluediff marketplace")
        );
        assert_eq!(seen(dir.path()).lines().count(), 1);
    }

    /// Without the filter, Codex can download its plugin catalog first
    /// (CD-472): that call hangs here.
    #[test]
    fn codex_is_asked_only_about_this_marketplace() {
        let (_dir, mut agent) = fake(
            r#"[ "$*" = "plugin list --marketplace cluediff --json" ] || exec sleep 60
            echo '{"installed":[{"pluginId":"open-in-cluediff@cluediff","enabled":true}]}'"#,
        );
        agent.kind = AgentKind::Codex;
        assert_eq!(installed(&agent), Ok(Listed::On));
    }

    #[test]
    fn codex_errors_never_quote_the_users_settings() {
        let (_dir, mut agent) = fake(r#"echo "config.toml: invalid_setting = secret" >&2; exit 1"#);
        agent.kind = AgentKind::Codex;
        let error = installed(&agent).unwrap_err();
        assert!(error.contains("config.toml"));
        assert!(!error.contains("secret"));
    }

    #[test]
    fn codex_lists_only_the_installed_plugin_from_this_marketplace() {
        let listed = |id: &str, enabled| {
            codex_listed(
                &serde_json::json!({
                    "installed":[{"pluginId":id, "enabled":enabled}]
                })
                .to_string(),
            )
        };
        assert_eq!(listed(PLUGIN_ID, true), Ok(Listed::On));
        assert_eq!(listed(PLUGIN_ID, false), Ok(Listed::Off));
        assert_eq!(listed("open-in-cluediff@other", true), Ok(Listed::Missing));
        assert_eq!(
            codex_listed(r#"{"installed":[], "available":[{}]}"#),
            Ok(Listed::Missing)
        );
        assert!(codex_listed("[]").is_err());
    }

    #[test]
    fn a_long_message_is_cut() {
        let long = "x".repeat(700);
        assert_eq!(shortened(&long).chars().count(), 601);
        assert_eq!(shortened("short"), "short");
    }
}
