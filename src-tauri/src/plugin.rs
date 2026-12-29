//! The two plugins share one skill, marketplace name and id. Show the
//! commands before installing, then run those exact arguments with the
//! user's agent in an empty private folder. No project settings or shell.
//! Each marketplace is pinned to the running app's release tag. Neither
//! agent can move one to another tag, so an update takes ClueDiff's own away
//! and adds it again (CD-408).

use crate::ask::AgentKind;
use crate::ask::agent::{Agent, NO_STATISTICS};
use crate::git::{ASK_PREFIX, TempDir, private_dir};
use crate::process::{has_exited, kill, kill_group, read_capped_in_thread, spawn};
use serde::Deserialize;
use std::path::Path;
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

/// Its address, for git and Codex.
const REPOSITORY_URL: &str = "https://github.com/elibattistoni/cluediff.git";

/// The plugin's manifest in this app's source: the same as at its release tag.
const MANIFEST: &str = include_str!("../../claude-code-plugin/.claude-plugin/plugin.json");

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
        add.extend([REPOSITORY_URL.into(), "--ref".into(), format!("v{version}")]);
        return [add, words(&["plugin", "add", PLUGIN_ID])];
    }
    add.push(marketplace_source(version));
    add.extend(words(&["--scope", "user"]));
    [
        add,
        words(&["plugin", "install", PLUGIN_ID, "--scope", "user"]),
    ]
}

/// The command that takes an older release's marketplace away, before
/// [`commands`] add this one's. Claude Code uninstalls the plugin with it.
/// Without the scope it would also remove a project's own.
pub fn remove_source(kind: AgentKind) -> Vec<String> {
    let scope: &[&str] = match kind {
        AgentKind::Claude => &["--scope", "user"],
        AgentKind::Codex => &[],
    };
    ["plugin", "marketplace", "remove", MARKETPLACE]
        .iter()
        .chain(scope)
        .map(|w| (*w).to_owned())
        .collect()
}

/// The version of the plugin at this app's release tag.
pub fn shipped_version() -> String {
    #[derive(Deserialize)]
    struct Manifest {
        version: String,
    }
    serde_json::from_str::<Manifest>(MANIFEST)
        .map(|manifest| manifest.version)
        .unwrap_or_default()
}

/// Whether version `a` (`1.2.3`) is older than `b`; `false` when either is
/// written another way: then no update is offered.
fn older(a: &str, b: &str) -> bool {
    let numbers = |version: &str| {
        version
            .split('.')
            .map(|part| part.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()
            .filter(|parts| parts.len() == 3)
    };
    matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a < b)
}

/// Whether the plugin is installed for the user, and turned on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listed {
    /// Not at user scope (a project's own install doesn't count: it isn't
    /// there outside that project).
    Missing,
    /// With its version, when the agent says it.
    On(Option<String>),
    /// Installed for the user, but turned off.
    Off,
}

/// Whether the plugin is installed for the user, and up to date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Missing,
    UpToDate,
    /// From ClueDiff's repository, at this older version. An older one from
    /// the user's own source (e.g. a folder) is theirs to update.
    Outdated(String),
    Off,
}

pub fn status(agent: &Agent) -> Result<Status, String> {
    Ok(match installed(agent)? {
        Listed::Missing => Status::Missing,
        Listed::Off => Status::Off,
        Listed::On(Some(version))
            if older(&version, &shipped_version()) && source(agent)? == Source::Ours =>
        {
            Status::Outdated(version)
        }
        Listed::On(_) => Status::UpToDate,
    })
}

/// Where the agent's marketplace named [`MARKETPLACE`] comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Missing,
    /// ClueDiff's repository, at any release.
    Ours,
    /// Anything else, e.g. a folder: never removed.
    Other,
}

fn source(agent: &Agent) -> Result<Source, String> {
    let out = run(
        agent,
        &["plugin", "marketplace", "list", "--json"],
        LIST_LIMIT,
    )
    .map_err(|failed| match failed {
        Failed::TooLong(error) | Failed::Other(error) => error,
    })?;
    source_in(agent.kind, &out)
}

/// Claude Code prints an array, and names a GitHub repository or a git
/// address; Codex an object, with a git address.
fn source_in(kind: AgentKind, out: &str) -> Result<Source, String> {
    #[derive(Deserialize)]
    struct Claude {
        name: String,
        repo: Option<String>,
        url: Option<String>,
    }
    #[derive(Deserialize)]
    struct CodexList {
        marketplaces: Vec<Codex>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Codex {
        name: String,
        marketplace_source: Option<CodexSource>,
    }
    #[derive(Deserialize)]
    struct CodexSource {
        source: Option<String>,
    }

    let unread = || format!("Couldn't read {}'s list of plugin sources.", kind.name());
    // `None`: no such marketplace. `Some(None)`: one without an address.
    let address: Option<Option<String>> = match kind {
        AgentKind::Claude => {
            // Nothing printed: none.
            let json = match json_array(out) {
                Some(json) => json,
                None if out.trim().is_empty() => return Ok(Source::Missing),
                None => return Err(unread()),
            };
            serde_json::from_str::<Vec<Claude>>(&json)
                .map_err(|_| unread())?
                .into_iter()
                .find(|entry| entry.name == MARKETPLACE)
                .map(|entry| entry.repo.or(entry.url))
        }
        AgentKind::Codex => serde_json::from_str::<CodexList>(out)
            .map_err(|_| unread())?
            .marketplaces
            .into_iter()
            .find(|entry| entry.name == MARKETPLACE)
            .map(|entry| entry.marketplace_source.and_then(|from| from.source)),
    };
    Ok(match address {
        None => Source::Missing,
        Some(Some(address)) if is_ours(&address) => Source::Ours,
        Some(_) => Source::Other,
    })
}

/// `elibattistoni/cluediff`, or its `https://` address on GitHub.
fn is_ours(address: &str) -> bool {
    let name = address
        .strip_prefix("https://github.com/")
        .unwrap_or(address);
    name.strip_suffix(".git")
        .unwrap_or(name)
        .eq_ignore_ascii_case(REPOSITORY)
}

/// Whether the plugin is installed for the user, and its version.
fn installed(agent: &Agent) -> Result<Listed, String> {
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
        version: Option<String>,
    }

    let list: List = serde_json::from_str(out)
        .map_err(|_| "Couldn't read Codex's list of plugins.".to_owned())?;
    Ok(
        match list
            .installed
            .into_iter()
            .find(|e| e.plugin_id == PLUGIN_ID)
        {
            None => Listed::Missing,
            Some(entry) if entry.enabled => Listed::On(entry.version),
            Some(_) => Listed::Off,
        },
    )
}

/// The JSON array in Claude Code's output, printed over many lines (2.1.x):
/// it starts at the first line that opens it, so a line logged before it is
/// skipped.
fn json_array(out: &str) -> Option<String> {
    let start = out
        .lines()
        .position(|line| line.trim_start().starts_with('['))?;
    Some(out.lines().skip(start).collect::<Vec<_>>().join("\n"))
}

/// Whether `claude plugin list --json`'s output holds the plugin.
fn is_listed(out: &str) -> Result<Listed, String> {
    #[derive(Deserialize)]
    struct Entry {
        id: String,
        // Older versions may leave them out: then user scope, turned on.
        scope: Option<String>,
        enabled: Option<bool>,
        version: Option<String>,
    }
    let Some(json) = json_array(out) else {
        return if out.trim().is_empty() {
            Ok(Listed::Missing)
        } else {
            Err("Couldn't read Claude Code's list of plugins.".to_owned())
        };
    };
    let entries: Vec<Entry> = serde_json::from_str(&json)
        .map_err(|_| "Couldn't read Claude Code's list of plugins.".to_owned())?;
    let mine = entries
        .into_iter()
        .find(|entry| entry.id == PLUGIN_ID && entry.scope.as_deref().unwrap_or("user") == "user");
    Ok(match mine {
        None => Listed::Missing,
        Some(entry) if entry.enabled == Some(false) => Listed::Off,
        Some(entry) => Listed::On(entry.version),
    })
}

/// Installs or updates the plugin: adds the marketplace, then the plugin.
/// Another release's marketplace, which both agents refuse to replace, is
/// removed first (also one left behind by a removed plugin).
pub fn install(agent: &Agent, version: &str) -> Result<(), String> {
    install_checked(agent, version, tag_published)
}

/// `published` says whether a release's tag can be downloaded.
fn install_checked(
    agent: &Agent,
    version: &str,
    published: impl Fn(&Agent, &str) -> Result<(), String>,
) -> Result<(), String> {
    let step = |command: Vec<String>| {
        let words: Vec<&str> = command.iter().map(String::as_str).collect();
        run(agent, &words, INSTALL_LIMIT)
            .map(drop)
            .map_err(|failed| match failed {
                Failed::TooLong(error) | Failed::Other(error) => error,
            })
    };
    let replaces = match source(agent)? {
        Source::Missing => false,
        Source::Ours => true,
        Source::Other => {
            return Err(format!(
                "{} already has a plugin source named {MARKETPLACE} that isn't ClueDiff's \
                 repository on GitHub. ClueDiff leaves it as it is.",
                agent.kind.name()
            ));
        }
    };
    if replaces {
        // Claude Code uninstalls the plugin with its marketplace: offline,
        // the user would be left without it.
        published(agent, version)?;
        // Stopped halfway, it may have uninstalled the plugin already.
        step(remove_source(agent.kind)).map_err(|error| {
            format!("{error} The plugin may already be removed: try again here.")
        })?;
    }
    for command in commands(agent.kind, version) {
        step(command).map_err(|error| {
            if replaces {
                format!("{error} The older version's source is already removed: try again here.")
            } else {
                error
            }
        })?;
    }
    Ok(())
}

/// Asks GitHub for the release's tag, with the git the agents use.
fn tag_published(agent: &Agent, version: &str) -> Result<(), String> {
    let mut cmd = Command::new("/usr/bin/git");
    cmd.args(["ls-remote", "--exit-code", REPOSITORY_URL])
        .arg(format!("refs/tags/v{version}"))
        // Never waits for a password.
        .env("GIT_TERMINAL_PROMPT", "0");
    // Its own message can quote the user's git settings: left out.
    finish(cmd, "git ls-remote", &agent.home, LIST_LIMIT)
        .ok()
        .filter(|done| done.success)
        .map(drop)
        .ok_or_else(|| {
            format!(
                "Couldn't find ClueDiff {version}'s plugin on GitHub, so nothing was changed. \
                 Check your connection, then try again."
            )
        })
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
    let mut cmd = Command::new(&agent.program);
    cmd.args(args);
    if agent.kind == AgentKind::Claude {
        cmd.env("CLAUDE_CODE_PLUGIN_PREFER_HTTPS", "1");
        // As for Ask why: an opt-out in the user's shell startup file
        // doesn't reach the emptied environment (CD-483).
        cmd.envs(NO_STATISTICS);
    }
    let done = finish(cmd, &shown, &agent.home, limit)?;
    if !done.success {
        let message = if done.err.trim().is_empty() {
            done.out.trim()
        } else {
            done.err.trim()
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
        // About a list, either output can name the user's own sources, maybe
        // with a token in an address: never in a message.
        if args.contains(&"list") {
            return Err(format!("{shown} failed. Run it in Terminal for details.").into());
        }
        return Err(format!("{shown} failed: {}", shortened(message)).into());
    }
    Ok(done.out)
}

/// What a command that ended printed.
struct Done {
    success: bool,
    out: String,
    err: String,
}

/// Runs a command, for `limit` at most, in an empty folder and with only
/// the variables set here or already on it. `shown` names it in messages.
fn finish(mut cmd: Command, shown: &str, home: &Path, limit: Duration) -> Result<Done, Failed> {
    // Empty and private, deleted afterwards: no project settings in it.
    let folder = TempDir::new_in(&private_dir()?, ASK_PREFIX)
        .map_err(|e| format!("temporary folder: {e}"))?;
    let own: Vec<_> = cmd
        .get_envs()
        .filter_map(|(name, value)| Some((name.to_owned(), value?.to_owned())))
        .collect();
    cmd.current_dir(folder.path())
        .env_clear()
        .envs(own)
        .env("HOME", home)
        .env("PATH", PATH)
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
    Ok(Done {
        success: status.success(),
        out,
        err,
    })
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
        assert_eq!(is_listed(listed), Ok(Listed::On(None)));
        assert_eq!(is_listed(r#"[{"id":"other@x"}]"#), Ok(Listed::Missing));
        assert_eq!(is_listed("[]"), Ok(Listed::Missing));
        assert_eq!(is_listed(""), Ok(Listed::Missing));
        // A line logged before the JSON is skipped.
        assert_eq!(
            is_listed("Loading…\n[\n  {\"id\":\"open-in-cluediff@cluediff\"}\n]\n"),
            Ok(Listed::On(None))
        );
        // Claude Code's own fields: turned off, or only a project's.
        let entry = |scope: &str, enabled: bool| {
            format!(
                r#"[{{"id":"open-in-cluediff@cluediff","scope":"{scope}","enabled":{enabled}}}]"#
            )
        };
        assert_eq!(is_listed(&entry("user", true)), Ok(Listed::On(None)));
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
        assert_eq!(lines.len(), 3, "{seen}");
        assert!(
            lines[0].starts_with("plugin marketplace list --json|1||"),
            "{seen}"
        );
        assert!(
            lines[1].starts_with(
                "plugin marketplace add elibattistoni/cluediff#v1.0.0 --scope user|1||"
            ),
            "{seen}"
        );
        assert!(
            lines[2].starts_with("plugin install open-in-cluediff@cluediff --scope user|1||"),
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
        assert_eq!(seen(dir.path()), "1|1\n".repeat(4));
    }

    #[test]
    fn a_failing_command_stops_the_install_with_its_message() {
        let (dir, agent) = fake(
            r#"[ "$3" = list ] && exit
            echo "$*" >> "$HOME/seen"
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
        assert_eq!(installed(&agent), Ok(Listed::On(None)));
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
        let (dir, mut agent) = fake(
            r#"[ "$3" = list ] && { echo '{"marketplaces":[]}'; exit; }
            echo "$*" >> "$HOME/seen""#,
        );
        agent.kind = AgentKind::Codex;
        install(&agent, "1.2.3").unwrap();
        assert_eq!(
            seen(dir.path()),
            "plugin marketplace add https://github.com/elibattistoni/cluediff.git --ref v1.2.3\nplugin add open-in-cluediff@cluediff\n"
        );
        let (dir, mut agent) = fake(
            r#"[ "$3" = list ] && { echo '{"marketplaces":[]}'; exit; }
            echo "$*" >> "$HOME/seen"; echo "already added from a different source" >&2; exit 1"#,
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
        assert_eq!(installed(&agent), Ok(Listed::On(None)));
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
        assert_eq!(listed(PLUGIN_ID, true), Ok(Listed::On(None)));
        assert_eq!(listed(PLUGIN_ID, false), Ok(Listed::Off));
        assert_eq!(listed("open-in-cluediff@other", true), Ok(Listed::Missing));
        assert_eq!(
            codex_listed(r#"{"installed":[], "available":[{}]}"#),
            Ok(Listed::Missing)
        );
        assert!(codex_listed("[]").is_err());
    }

    #[test]
    fn a_failed_list_never_shows_the_users_sources() {
        for (kind, to) in BOTH.into_iter().flat_map(|kind| [(kind, 1), (kind, 2)]) {
            let (_dir, mut agent) = fake(&format!(
                r#"echo '[{{"name":"x","url":"https://token@example.com/x.git"}}]' >&{to}; exit 1"#
            ));
            agent.kind = kind;
            for error in [
                source(&agent).unwrap_err(),
                installed(&agent).unwrap_err(),
                install(&agent, "1.2.3").unwrap_err(),
            ] {
                assert!(error.contains("list"), "{error}");
                assert!(!error.contains("token"), "{error}");
            }
        }
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(older("0.2.9", "0.2.10"));
        assert!(older("0.9.9", "1.0.0"));
        assert!(!older("0.2.2", "0.2.2"));
        assert!(!older("0.3.0", "0.2.2"));
        // Not a version it knows how to read: no update.
        for odd in ["unknown", "", "1.0", "1.0.0-beta"] {
            assert!(!older(odd, "9.9.9"), "{odd}");
            assert!(!older("0.0.1", odd), "{odd}");
        }
        assert!(older("0.0.1", &shipped_version()));
    }

    /// As each agent printed them on 29 Dec 2026 (Claude Code 2.1.358,
    /// codex-cli 0.180.0), without the folders.
    #[test]
    fn tells_cluediffs_own_source_from_the_users() {
        let claude = |entry: &str| source_in(AgentKind::Claude, &format!("[\n  {entry}\n]\n"));
        assert_eq!(
            claude(
                r#"{"name":"cluediff","source":"github","repo":"elibattistoni/cluediff","ref":"v0.1.1"}"#
            ),
            Ok(Source::Ours)
        );
        assert_eq!(
            claude(
                r#"{"name":"cluediff","source":"git","url":"https://github.com/elibattistoni/cluediff.git"}"#
            ),
            Ok(Source::Ours)
        );
        assert_eq!(
            claude(r#"{"name":"cluediff","source":"directory","path":"/Users/me/cluediff"}"#),
            Ok(Source::Other)
        );
        assert_eq!(
            claude(r#"{"name":"cluediff","source":"github","repo":"someone/cluediff"}"#),
            Ok(Source::Other)
        );
        assert_eq!(
            claude(r#"{"name":"other","source":"github","repo":"elibattistoni/cluediff"}"#),
            Ok(Source::Missing)
        );
        assert_eq!(source_in(AgentKind::Claude, ""), Ok(Source::Missing));
        assert!(source_in(AgentKind::Claude, "not json").is_err());

        let codex = |entry: &str| {
            source_in(
                AgentKind::Codex,
                &format!(r#"{{"marketplaces":[{{"name":"openai-curated"}},{entry}]}}"#),
            )
        };
        assert_eq!(
            codex(
                r#"{"name":"cluediff","marketplaceSource":{"sourceType":"git","source":"https://github.com/elibattistoni/cluediff.git"}}"#
            ),
            Ok(Source::Ours)
        );
        assert_eq!(
            codex(
                r#"{"name":"cluediff","marketplaceSource":{"sourceType":"local","source":"/Users/me/cluediff"}}"#
            ),
            Ok(Source::Other)
        );
        assert_eq!(codex(r#"{"name":"cluediff"}"#), Ok(Source::Other));
        assert_eq!(codex(r#"{"name":"other"}"#), Ok(Source::Missing));
        assert!(source_in(AgentKind::Codex, "[]").is_err());
        // An address that only starts or ends like ClueDiff's isn't it.
        for address in [
            "https://github.com/elibattistoni/cluediff-fork.git",
            "https://example.com/elibattistoni/cluediff.git",
            "https://github.com.example.com/elibattistoni/cluediff",
        ] {
            assert!(!is_ours(address), "{address}");
        }
    }

    /// An agent that has the plugin at `version`, its marketplace from
    /// `address`, and fails `fails` (`list`, `add`…). It notes what changes.
    fn with_plugin(kind: AgentKind, version: &str, address: &str, fails: &str) -> (TempDir, Agent) {
        let (list, sources) = match kind {
            AgentKind::Claude => (
                format!(r#"[{{"id":"{PLUGIN_ID}","version":"{version}"}}]"#),
                format!(r#"[{{"name":"cluediff","repo":"{address}"}}]"#),
            ),
            AgentKind::Codex => (
                format!(
                    r#"{{"installed":[{{"pluginId":"{PLUGIN_ID}","enabled":true,"version":"{version}"}}]}}"#
                ),
                format!(
                    r#"{{"marketplaces":[{{"name":"cluediff","marketplaceSource":{{"source":"{address}"}}}}]}}"#
                ),
            ),
        };
        let (dir, mut agent) = fake(&format!(
            r#"case "$*" in
            "plugin marketplace list"*) echo '{sources}'; exit;;
            "plugin list"*) echo '{list}'; exit;;
            esac
            echo "$*" >> "$HOME/seen"
            [ "$3" != "{fails}" ]"#
        ));
        agent.kind = kind;
        (dir, agent)
    }

    const BOTH: [AgentKind; 2] = [AgentKind::Claude, AgentKind::Codex];

    #[test]
    fn an_older_plugin_from_cluediffs_repository_is_outdated() {
        for kind in BOTH {
            let status_of = |version: &str, address: &str| {
                let (_dir, agent) = with_plugin(kind, version, address, "");
                status(&agent)
            };
            assert_eq!(
                status_of("0.0.1", REPOSITORY_URL),
                Ok(Status::Outdated("0.0.1".into()))
            );
            assert_eq!(
                status_of(&shipped_version(), REPOSITORY_URL),
                Ok(Status::UpToDate)
            );
            assert_eq!(status_of("99.0.0", REPOSITORY_URL), Ok(Status::UpToDate));
            // The user's own folder: theirs to update.
            assert_eq!(
                status_of("0.0.1", "/Users/me/cluediff"),
                Ok(Status::UpToDate)
            );
        }
    }

    #[test]
    fn an_update_replaces_the_older_releases_source() {
        for kind in BOTH {
            let (dir, agent) = with_plugin(kind, "0.0.1", REPOSITORY_URL, "");
            install_checked(&agent, "1.2.3", |_, _| Ok(())).unwrap();
            let mut expected = vec![remove_source(kind).join(" ")];
            expected.extend(commands(kind, "1.2.3").map(|words| words.join(" ")));
            assert_eq!(seen(dir.path()).lines().collect::<Vec<_>>(), expected);
        }
        assert_eq!(
            remove_source(AgentKind::Claude).join(" "),
            "plugin marketplace remove cluediff --scope user"
        );
        assert_eq!(
            remove_source(AgentKind::Codex).join(" "),
            "plugin marketplace remove cluediff"
        );
    }

    /// Offline, Claude Code's plugin would be gone with its source.
    #[test]
    fn nothing_changes_when_the_new_release_cant_be_reached() {
        for kind in BOTH {
            let (dir, agent) = with_plugin(kind, "0.0.1", REPOSITORY_URL, "");
            let error = install_checked(&agent, "1.2.3", |_, _| Err("offline".into())).unwrap_err();
            assert_eq!(error, "offline");
            assert_eq!(seen(dir.path()), "");
        }
    }

    #[test]
    fn an_update_that_fails_halfway_says_to_try_again() {
        for kind in BOTH {
            let (dir, agent) = with_plugin(kind, "0.0.1", REPOSITORY_URL, "add");
            let error = install_checked(&agent, "1.2.3", |_, _| Ok(())).unwrap_err();
            assert!(error.contains("plugin marketplace add"), "{error}");
            assert!(error.ends_with("try again here."), "{error}");
            assert_eq!(seen(dir.path()).lines().count(), 2, "removed, then failed");
            // Nothing is added when the removal itself fails.
            let (dir, agent) = with_plugin(kind, "0.0.1", REPOSITORY_URL, "remove");
            let error = install_checked(&agent, "1.2.3", |_, _| Ok(())).unwrap_err();
            assert!(
                error.contains("may already be removed: try again here."),
                "{error}"
            );
            assert_eq!(seen(dir.path()).lines().count(), 1);
        }
    }

    #[test]
    fn the_users_own_source_is_never_removed() {
        for kind in BOTH {
            let (dir, agent) = with_plugin(kind, "0.0.1", "/Users/me/cluediff", "");
            let error = install_checked(&agent, "1.2.3", |_, _| Ok(())).unwrap_err();
            assert!(error.contains("leaves it as it is"), "{error}");
            assert_eq!(seen(dir.path()), "");
        }
    }

    #[test]
    fn a_long_message_is_cut() {
        let long = "x".repeat(700);
        assert_eq!(shortened(&long).chars().count(), 601);
        assert_eq!(shortened("short"), "short");
    }
}
