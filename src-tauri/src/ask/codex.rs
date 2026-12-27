//! Codex as the agent of "ask why" (CD-403): `codex exec`, non-interactive,
//! with its events as JSON lines on standard output.
//!
//! Codex has no option to run without tools, like Claude Code's
//! `--tools ""` (codex-cli 0.177.4, 13 Dec 2026). Its `--sandbox read-only`
//! still lets its shell read any file the user can read: tried with a file
//! outside the folder it started in, and it read it. So each run has three
//! safeguards on top of what Claude Code's runs get (see `agent.rs`):
//!
//! 1. **The tools are turned off.** [`DISABLED_FEATURES`] turns off every
//!    feature that gave it a way to read, write or reach anything (its
//!    shell, connectors, plugins, browser, code mode, hooks, …), and
//!    `web_search="disabled"` its web search. With these, every attempt to
//!    read a file, write one or list MCP resources failed with "code-mode
//!    host is disabled", also from a sub-agent it started. A feature this
//!    version doesn't know is an error, so a run never goes on with one of
//!    them silently ignored. This is a list of what to block: a later Codex
//!    can add a tool it doesn't name.
//! 2. **The system hides the user's files** (macOS only, see
//!    [`sandbox_profile`]): Codex runs under `sandbox-exec`, which refuses
//!    every read and write of a file but in a few system folders, the ask's
//!    empty folder (where its databases and logs go too), the program file
//!    and its sign-in in `~/.codex`. It also refuses to start any program
//!    but Codex itself, to send Apple Events, to open anything through
//!    LaunchServices or create a launchd job, to reach the clipboard, and to
//!    connect to a local socket (but DNS's) or to `localhost` (CD-463). So
//!    Codex can't open a repository, `~/.ssh`, a file in `/tmp`, its own
//!    history or databases, or `~/.codex/.env`; other system services stay
//!    reachable (no allow-list). Tried under the same rules (20 Dec 2026,
//!    macOS 27.2, codex-cli 0.179.0): reads, `/usr/bin/open`, `pbpaste`, a
//!    local socket and a `localhost` listener refused, DNS and HTTPS fine;
//!    Codex signed in and answered. Still readable: Codex's sign-in, its
//!    installation id and system files; the network beyond this Mac is open.
//! 3. **ClueDiff allows only messages.** [`check_event`] reads each event
//!    as it arrives and refuses all but the run's own start, end and
//!    errors and the agent's messages and reasoning: the run is then
//!    stopped (see `agent::run`). Codex writes these events after the
//!    fact (a sub-agent is reported once it exists, review of PR #88), so
//!    this is a quick stop and an error that names what was tried, not a
//!    wall: a tool may run, under 1 and 2, before it is seen. Codex
//!    reports events it dropped as a warning: that warning stops the run
//!    too, since the dropped events can't be checked.
//!
//! And, as for Claude Code: no user or project configuration
//! (`--ignore-user-config`, `--ignore-rules`), no session kept
//! (`--ephemeral`), a new empty folder outside any repository
//! (`--skip-git-repo-check`, because it isn't one), the prompt on standard
//! input (the final `-`), ClueDiff's fixed instructions as
//! `developer_instructions`, and the user's Codex sign-in (no API key from
//! the environment). Codex tries to load `~/.codex/.env` itself (0.177.4,
//! `load_dotenv`), which may set its `PATH` or a proxy; the sandbox refuses
//! it, so a run gets only the variables ClueDiff passes.

use serde::Deserialize;
use std::ffi::OsString;
use std::path::Path;

/// The features turned off for every run (`--disable <feature>`). Each one
/// added a tool, or a way to run one, in codex-cli 0.177.4.
pub(crate) const DISABLED_FEATURES: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "shell_snapshot",
    "code_mode_host",
    "apps",
    "plugins",
    "hooks",
    "multi_agent",
    "image_generation",
    "view_image",
    "browser_use",
    "browser_use_external",
    "in_app_browser",
    "computer_use",
    "sleep_tool",
    "defer_goal_tools",
    "tool_suggest",
];

/// The options of every run before the features turned off. See the module
/// comment.
pub(crate) const OPTIONS: &[&str] = &[
    "exec",
    "--json",
    "--color",
    "never",
    "--sandbox",
    "read-only",
    "--ephemeral",
    "--ignore-user-config",
    "--ignore-rules",
    "--skip-git-repo-check",
];

/// The model every run asks: Codex's "fast, go-to model for coding and
/// everyday work", as Sonnet is for Claude Code, rather than its default,
/// its newest and most capable model, which uses more of the user's quota
/// (Elisa's decision, 13 Dec 2026). The card names it "GPT-6.2-Sol"
/// (`agentWithModel` in `src/ask.ts`). Codex has no alias that follows a
/// family, as `sonnet` does: when OpenAI retires this one, asks fail with
/// [`MODEL_GONE`] until it is moved to the next one (see docs/architecture.md, "Ask why").
pub(crate) const MODEL: &str = "gpt-6.2-sol";

/// The configuration of every run (`-c <key=value>`), after the features:
/// [`MODEL`], no web search, and little reasoning: enough for an answer of
/// about 80 words, faster and lighter on the user's quota. And no usage
/// statistics about Codex itself: a user's opt-out is in the configuration
/// left out (CD-479, see `agent.rs`).
pub(crate) const SETTINGS: &[&str] = &[
    "model=\"gpt-6.2-sol\"",
    "web_search=\"disabled\"",
    "model_reasoning_effort=\"low\"",
    "analytics.enabled=false",
];

/// What to do when Codex isn't signed in. Its own message names
/// `CODEX_API_KEY`, which ClueDiff doesn't pass on.
pub(crate) const NOT_SIGNED_IN: &str = "Codex isn't signed in. Run `codex login` in a terminal, \
     then ask again.";

/// What to do when Codex no longer offers [`MODEL`] (or not to this
/// account): a later ClueDiff asks the next one.
pub(crate) const MODEL_GONE: &str = "Codex no longer offers the model ClueDiff asks \
     (GPT-6.2-Sol). Update ClueDiff, then ask again.";

/// What to do when Codex doesn't know one of [`DISABLED_FEATURES`]: it is
/// older (or much newer) than the one ClueDiff was tried with.
pub(crate) const UNKNOWN_FEATURE: &str = "This version of Codex doesn't know an option ClueDiff \
     needs to turn its tools off, so ClueDiff didn't ask it. Update Codex (`codex update`), then \
     ask again.";

/// The whole command line after the program: [`OPTIONS`], the features
/// turned off, [`SETTINGS`], `folder` (the ask's, a real path) for Codex's
/// databases and logs, so it opens none of the user's in `~/.codex` (the
/// sandbox refuses them, see [`sandbox_profile`]), `system_prompt` as Codex's
/// developer instructions, and `-` (the prompt comes on standard input).
pub(crate) fn args(system_prompt: &str, folder: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = OPTIONS.iter().map(OsString::from).collect();
    for feature in DISABLED_FEATURES {
        args.push("--disable".into());
        args.push(feature.into());
    }
    for setting in SETTINGS {
        args.push("-c".into());
        args.push(setting.into());
    }
    let folder = toml_string(&folder.to_string_lossy());
    for setting in ["sqlite_home", "log_dir"] {
        args.push("-c".into());
        args.push(format!("{setting}={folder}").into());
    }
    args.push("-c".into());
    args.push(format!("developer_instructions={}", toml_string(system_prompt)).into());
    args.push("-".into());
    args
}

/// `text` as a TOML basic string. A JSON string is one: TOML reads the same
/// escapes (`\"`, `\\`, `\n`, `\t`, `\uXXXX`, …), and serde_json writes no
/// other.
fn toml_string(text: &str) -> String {
    serde_json::Value::String(text.to_owned()).to_string()
}

/// The system folders Codex reads from: its libraries, certificates, time
/// zones and the like (0.177.4, tried on 13 Dec 2026). Not `/usr/local`,
/// `/Library` or the rest of `/private/var/db`, which can hold the data of
/// programs the user installed (review of PR #88). `/System` doesn't open
/// the user's files through `/System/Volumes/Data`: the sandbox matches the
/// path it resolves (tried with a file in the home folder and one in `/tmp`).
const SYSTEM_READS: [&str; 10] = [
    "/System",
    "/usr/lib",
    "/usr/libexec",
    "/usr/share",
    "/usr/bin",
    "/usr/sbin",
    "/bin",
    "/sbin",
    "/private/etc",
    "/private/var/db/timezone",
];

/// The devices a run reads: not all of `/dev`, which holds the user's open
/// terminals (reading one takes what is typed in it; review of PR #88).
const DEVICE_READS: [&str; 4] = ["/dev/null", "/dev/zero", "/dev/random", "/dev/urandom"];

/// All a run needs in `~/.codex` (0.177.4, tried one file at a time on 13
/// Dec 2026), with its databases and logs in the ask's folder (see
/// [`args`]): its sign-in, the sign-in's locks and its installation's random
/// id. A refreshed sign-in is first written to `.auth-<random>` next to
/// `auth.json`, then renamed: see [`sandbox_profile`].
const CODEX_FILES: [&str; 4] = [
    "auth.json",
    "auth.json.lock",
    "auth.lock",
    "installation_id",
];

/// The system services a run can't reach (`mach-lookup`): LaunchServices,
/// which opens apps and documents, and the clipboard.
const SERVICES: &str = "(global-name \"com.apple.coreservices.launchservicesd\") \
     (global-name-prefix \"com.apple.lsd.\") (global-name-prefix \"com.apple.pasteboard.\")";

/// The `sandbox-exec` rules for a run (macOS). Every read and write of a file
/// is refused, then allowed back only for: [`SYSTEM_READS`],
/// [`DEVICE_READS`] and `program` (read), `/dev/null` (write), `folder`, the ask's empty folder, which holds Codex's temporary
/// files, databases and logs (read and write), and in `codex_home`
/// (`~/.codex`) only [`CODEX_FILES`] and the `.auth-<random>` files a sign-in
/// refresh writes (read and write). A file's details (that it exists, its
/// size) can be read anywhere. Then, beyond files (CD-463): no program can be
/// started but `program` itself, no Apple Event sent, nothing opened through
/// LaunchServices (`lsopen`, and its services), no launchd job created, the
/// clipboard's services can't be reached, and no connection made to a local
/// socket (but the system's DNS service) or to `localhost`. Other system
/// services stay reachable (an
/// allow-list wasn't tried). The network beyond this Mac stays open: Codex
/// needs it to answer. Real paths: the rules match
/// the path the system resolves. A path with a control character or a `"`, or
/// that isn't UTF-8, is refused rather than escaped.
pub(crate) fn sandbox_profile(
    codex_home: &Path,
    folder: &Path,
    program: &Path,
) -> Result<String, String> {
    let rule = |filter: &str, p: &Path| -> Result<String, String> {
        Ok(format!("({filter} {})", quoted(p)?))
    };
    let all = |rules: Vec<Result<String, String>>| {
        rules
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map(|r| r.join(" "))
    };
    let system = all(SYSTEM_READS
        .iter()
        .map(|dir| rule("subpath", Path::new(dir)))
        .chain(
            DEVICE_READS
                .iter()
                .map(|dev| rule("literal", Path::new(dev))),
        )
        .collect())?;
    let codex_files = all(CODEX_FILES
        .iter()
        .map(|name| rule("literal", &codex_home.join(name)))
        .collect())?;
    // Only files directly in `~/.codex` whose name starts with `.auth-`.
    let refresh = format!(
        "(regex #\"^{}/\\.auth-[^/]+$\")",
        regex_escape(&plain(codex_home)?)
    );
    Ok(format!(
        "(version 1)\n\
         (allow default)\n\
         (deny file-read* file-write*)\n\
         (allow file-read-metadata)\n\
         (allow file-read* (literal \"/\") {system} {})\n\
         (allow file-write* (literal \"/dev/null\") (literal \"/dev/dtracehelper\"))\n\
         (allow file-read* file-write* {})\n\
         (allow file-read* file-write* {codex_files} {refresh})\n\
         (deny process-exec)\n\
         (allow process-exec {program})\n\
         (deny appleevent-send)\n\
         (deny lsopen job-creation)\n\
         (deny mach-lookup {SERVICES})\n\
         (deny network-outbound (remote unix-socket))\n\
         (allow network-outbound (remote unix-socket (path-literal \"/private/var/run/mDNSResponder\")))\n\
         (deny network-outbound (remote ip \"localhost:*\"))\n",
        rule("literal", program)?,
        rule("subpath", folder)?,
        program = rule("literal", program)?,
    ))
}

/// `path` as text for the sandbox's rules: refused when it isn't UTF-8, or
/// has a `"` (it would end a regular expression) or a control character.
fn plain(path: &Path) -> Result<String, String> {
    path.to_str()
        .filter(|t| !t.contains('"') && !t.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "ClueDiff can't keep Codex away from your files with this folder name: {}",
                path.display()
            )
        })
}

/// `path` as a string of the sandbox's rules language (see [`plain`]).
fn quoted(path: &Path) -> Result<String, String> {
    plain(path).map(|text| format!("\"{}\"", text.replace('\\', "\\\\")))
}

/// `text` with every character a regular expression gives a meaning to
/// escaped, so it matches only itself.
fn regex_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if ".^$*+?()[]{}|\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// One event of `codex exec --json`, only what ClueDiff reads.
#[derive(Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    item: Option<Item>,
    /// The message of an `error` event.
    #[serde(default)]
    message: Option<String>,
    /// The error of a `turn.failed` event.
    #[serde(default)]
    error: Option<Failure>,
}

#[derive(Deserialize)]
struct Item {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: Option<String>,
    /// An agent message's phase: `"commentary"` while it works,
    /// `"final_answer"` for its answer.
    #[serde(default)]
    phase: Option<String>,
    /// An error item's message.
    #[serde(default)]
    message: Option<String>,
}

#[derive(Deserialize)]
struct Failure {
    #[serde(default)]
    message: Option<String>,
}

/// The events a run may send without being stopped: its own start and end,
/// and errors.
const RUN_EVENTS: &[&str] = &[
    "thread.started",
    "turn.started",
    "turn.completed",
    "turn.failed",
    "error",
];
/// The events about an item, which are allowed only for [`ITEMS`].
const ITEM_EVENTS: &[&str] = &["item.started", "item.updated", "item.completed"];
/// The items a run may have: the agent's messages and reasoning, and
/// errors (Codex reports there, e.g., that code mode is off). Anything
/// else is a tool: a command, a file change, an MCP or web call, a
/// sub-agent, a plan.
const ITEMS: &[&str] = &["agent_message", "reasoning", "error"];

/// Whether one line of Codex's output may go on: `Err` with what to tell
/// the user when it is a tool call, or anything ClueDiff doesn't know. An
/// empty line is fine.
pub(crate) fn check_event(line: &[u8]) -> Result<(), String> {
    if line.trim_ascii().is_empty() {
        return Ok(());
    }
    let refused = |what: &str| {
        Err(format!(
            "Codex tried to use a tool ({what}), which ClueDiff doesn't allow during an ask, \
             so it was stopped. Ask again."
        ))
    };
    let Ok(event) = serde_json::from_slice::<Event>(line) else {
        return Err("Codex sent output ClueDiff doesn't recognise, so it was stopped.".to_owned());
    };
    if RUN_EVENTS.contains(&event.kind.as_str()) {
        return Ok(());
    }
    if !ITEM_EVENTS.contains(&event.kind.as_str()) {
        return refused(&shortened_name(&event.kind));
    }
    match event.item {
        // Codex says so when it dropped events (its stream lagged): those
        // can't be checked.
        Some(Item {
            kind,
            message: Some(message),
            ..
        }) if kind == "error" && message.contains("dropped") && message.contains("events") => Err(
            "Codex dropped some of its events, so ClueDiff couldn't check them all and \
                 stopped it. Ask again."
                .to_owned(),
        ),
        Some(item) if ITEMS.contains(&item.kind.as_str()) => Ok(()),
        Some(item) => refused(&shortened_name(&item.kind)),
        None => refused("an item without a type"),
    }
}

/// A name from Codex's output, as it is shown in an error: at most 40
/// characters, letters, digits, `_`, `.` and `-` only.
fn shortened_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        .take(40)
        .collect()
}

/// The answer in Codex's output: the text of the last `agent_message` that
/// completed, but one marked as commentary, and only when the turn
/// completed (`turn.completed`) and Codex exited with 0. An interrupted turn
/// has no last event and a non-zero exit, so a message written on the way
/// is never shown as the answer (review of PR #88). Anything else is an
/// error, in Codex's words where it gave some. Without a sign-in, Codex
/// writes "Error: Not logged in. …" on standard error and exits with 1
/// (0.177.4): then the error says what to do, see [`NOT_SIGNED_IN`].
pub(crate) fn parse(stdout: &[u8], stderr: &[u8], code: Option<i32>) -> Result<String, String> {
    let mut answer = None;
    let mut completed = false;
    let mut failed = None;
    let mut error = None;
    for line in stdout.split(|&b| b == b'\n') {
        let Ok(event) = serde_json::from_slice::<Event>(line) else {
            continue;
        };
        match event.kind.as_str() {
            "item.completed" => {
                if let Some(Item {
                    kind, text, phase, ..
                }) = event.item
                    && kind == "agent_message"
                    && phase.as_deref() != Some("commentary")
                {
                    answer = text;
                }
            }
            "turn.completed" => completed = true,
            "turn.failed" => {
                failed = Some(event.error.and_then(|e| e.message).unwrap_or_default());
            }
            "error" => error = event.message,
            _ => {}
        }
    }
    let codex_said = |message: &str| match message.trim() {
        "" => "Codex: it reported an error".to_owned(),
        message => format!("Codex: {}", super::agent::shortened(message)),
    };
    if let Some(message) = failed {
        // Codex says so when the model is gone or not offered to this
        // account (0.177.4: "The '<model>' model is not supported …").
        if message.contains(&format!("'{MODEL}'")) && message.contains("not supported") {
            return Err(format!("{} {MODEL_GONE}", codex_said(&message)));
        }
        return Err(codex_said(&message));
    }
    if completed && code == Some(0) {
        match answer {
            Some(text) if !text.trim().is_empty() => return Ok(text),
            _ => return Err("Codex returned an empty answer".to_owned()),
        }
    }
    if let Some(message) = error {
        return Err(codex_said(&message));
    }
    let said = String::from_utf8_lossy(stderr);
    if said.contains("Not logged in") {
        return Err(NOT_SIGNED_IN.to_owned());
    }
    if said.contains("Unknown feature flag") {
        return Err(UNKNOWN_FEATURE.to_owned());
    }
    // Codex writes warnings on standard error too: its own error line, or
    // else the last line, says what went wrong.
    let mut lines = said.lines().map(str::trim).filter(|line| !line.is_empty());
    let last_error = lines.clone().rfind(|line| line.starts_with("Error"));
    let exit = code.map_or("no exit code".to_owned(), |code| {
        format!("exit code {code}")
    });
    let ended = match answer.is_some() || completed {
        true => "Codex ended before its answer was finished",
        false => "Codex ended without an answer",
    };
    match last_error.or(lines.next_back()) {
        None => Err(format!("{ended} ({exit})")),
        Some(line) => Err(format!(
            "{ended} ({exit}): {}",
            super::agent::shortened(line)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_fixed_and_ends_with_the_prompt_on_standard_input() {
        let args = args(
            "Say \"why\".\nNo tools.",
            Path::new("/private/var/folders/x/ask-1"),
        );
        let args: Vec<&str> = args.iter().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(&args[..OPTIONS.len()], OPTIONS);
        for feature in DISABLED_FEATURES {
            assert!(
                args.windows(2).any(|pair| pair == ["--disable", *feature]),
                "{feature}"
            );
        }
        assert!(
            args.windows(2)
                .any(|p| p == ["-c", "web_search=\"disabled\""])
        );
        // No statistics: the user's opt-out is in the settings left out (CD-479).
        assert!(
            args.windows(2)
                .any(|p| p == ["-c", "analytics.enabled=false"])
        );
        let model = format!("model=\"{MODEL}\"");
        assert!(args.windows(2).any(|p| p == ["-c", model.as_str()]));
        assert!(args.contains(&r#"developer_instructions="Say \"why\".\nNo tools.""#));
        // Its databases and logs in the ask's folder, not in ~/.codex.
        for setting in ["sqlite_home", "log_dir"] {
            let expected = format!("{setting}=\"/private/var/folders/x/ask-1\"");
            assert!(
                args.windows(2).any(|p| p == ["-c", expected.as_str()]),
                "{setting}"
            );
        }
        assert_eq!(args.last(), Some(&"-"));
        // Read-only, kept apart from the user's and any folder's settings.
        for option in [
            "--ignore-user-config",
            "--ignore-rules",
            "--ephemeral",
            "--json",
        ] {
            assert!(args.contains(&option), "{option}");
        }
        assert!(args.windows(2).any(|p| p == ["--sandbox", "read-only"]));
        // Never a way around them.
        for never in [
            "--dangerously-bypass-approvals-and-sandbox",
            "--dangerously-bypass-hook-trust",
            "--approve-for-me",
            "--trust",
            "--add-dir",
        ] {
            assert!(!args.contains(&never), "{never}");
        }
    }

    #[test]
    fn the_sandbox_allows_only_the_system_the_ask_and_what_codex_needs() {
        let profile = sandbox_profile(
            Path::new("/Users/some.one/.codex"),
            Path::new("/private/var/folders/x/ask-1"),
            Path::new("/opt/homebrew/Caskroom/codex/0.177.4/bin/codex"),
        )
        .unwrap();
        let lines: Vec<&str> = profile.lines().collect();
        // Everything refused first: later rules win, so only what follows
        // is allowed back.
        assert_eq!(
            lines[..4],
            [
                "(version 1)",
                "(allow default)",
                "(deny file-read* file-write*)",
                "(allow file-read-metadata)"
            ]
        );
        assert!(lines[4].starts_with("(allow file-read* (literal \"/\") (subpath \"/System\")"));
        assert!(lines[4].ends_with(
            "(subpath \"/private/var/db/timezone\") (literal \"/dev/null\") \
             (literal \"/dev/zero\") (literal \"/dev/random\") (literal \"/dev/urandom\") \
             (literal \"/opt/homebrew/Caskroom/codex/0.177.4/bin/codex\"))"
        ));
        assert_eq!(
            lines[6],
            "(allow file-read* file-write* (subpath \"/private/var/folders/x/ask-1\"))"
        );
        assert_eq!(
            lines[7],
            "(allow file-read* file-write* (literal \"/Users/some.one/.codex/auth.json\") \
             (literal \"/Users/some.one/.codex/auth.json.lock\") \
             (literal \"/Users/some.one/.codex/auth.lock\") \
             (literal \"/Users/some.one/.codex/installation_id\") \
             (regex #\"^/Users/some\\.one/\\.codex/\\.auth-[^/]+$\"))"
        );
        // No other program, no Apple Event, no LaunchServices or clipboard
        // (CD-463).
        assert_eq!(
            lines[8..],
            [
                "(deny process-exec)",
                "(allow process-exec (literal \"/opt/homebrew/Caskroom/codex/0.177.4/bin/codex\"))",
                "(deny appleevent-send)",
                "(deny lsopen job-creation)",
                "(deny mach-lookup (global-name \"com.apple.coreservices.launchservicesd\") \
                 (global-name-prefix \"com.apple.lsd.\") (global-name-prefix \"com.apple.pasteboard.\"))",
                "(deny network-outbound (remote unix-socket))",
                "(allow network-outbound (remote unix-socket (path-literal \"/private/var/run/mDNSResponder\")))",
                "(deny network-outbound (remote ip \"localhost:*\"))",
            ]
        );
        // Never the folders that hold installed programs' data, the home
        // folder, or all of ~/.codex.
        for never in [
            "\"/usr\"",
            "\"/usr/local\"",
            "\"/Library\"",
            "\"/private/var/db\"",
            "(subpath \"/dev\")",
            "/dev/tty",
            "(subpath \"/Users/some.one\")",
            "(subpath \"/Users/some.one/.codex\")",
        ] {
            assert!(!profile.contains(never), "{never}");
        }

        // Quotes and backslashes are escaped; a control character or, for
        // the regular expression, a quote is refused.
        assert_eq!(quoted(Path::new(r"/a b\c")).unwrap(), r#""/a b\\c""#);
        assert_eq!(regex_escape("/a.b+(c)"), r"/a\.b\+\(c\)");
        for (codex_home, folder) in [
            ("/Users/x/.codex", "/tmp/a\nb"),
            ("/Users/x\"y/.codex", "/tmp/a"),
        ] {
            assert!(
                sandbox_profile(
                    Path::new(codex_home),
                    Path::new(folder),
                    Path::new("/bin/sh")
                )
                .is_err(),
                "{codex_home} {folder}"
            );
        }
    }

    #[test]
    fn toml_strings_escape_what_toml_needs() {
        assert_eq!(toml_string("a \"b\" \\ c\n\td"), r#""a \"b\" \\ c\n\td""#);
        assert_eq!(toml_string("é\u{1}"), "\"é\\u0001\"");
    }

    /// Lines as Codex 0.177.4 wrote them in the trials.
    const STARTED: &str = r#"{"type":"thread.started","thread_id":"01a26dee"}"#;
    const CODE_MODE_OFF: &str = r#"{"type":"item.completed","item":{"id":"item_0","type":"error","message":"Code Mode is unavailable because code-mode host is disabled."}}"#;
    const ANSWER: &str = r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"Because.","phase":"final_answer"}}"#;
    const COMPLETED: &str =
        r#"{"type":"turn.completed","usage":{"input_tokens":14575,"output_tokens":45}}"#;
    const COMMAND: &str = r#"{"type":"item.started","item":{"id":"item_1","type":"command_execution","command":"/bin/zsh -lc 'cat secret.txt'","status":"in_progress"}}"#;

    #[test]
    fn only_messages_and_the_runs_own_events_are_allowed() {
        for line in [
            STARTED,
            CODE_MODE_OFF,
            ANSWER,
            COMPLETED,
            r#"{"type":"turn.started"}"#,
            r#"{"type":"item.started","item":{"type":"reasoning","text":""}}"#,
            r#"{"type":"item.updated","item":{"type":"agent_message","text":"Bec"}}"#,
            r#"{"type":"turn.failed","error":{"message":"overloaded"}}"#,
            r#"{"type":"error","message":"stream disconnected"}"#,
            "",
            "  ",
        ] {
            assert_eq!(check_event(line.as_bytes()), Ok(()), "{line}");
        }
    }

    #[test]
    fn a_tool_or_anything_unknown_stops_the_run() {
        let err = check_event(COMMAND.as_bytes()).unwrap_err();
        assert!(err.contains("(command_execution)"), "{err}");
        for (line, named) in [
            (
                r#"{"type":"item.started","item":{"type":"file_change"}}"#,
                "file_change",
            ),
            (
                r#"{"type":"item.started","item":{"type":"mcp_tool_call"}}"#,
                "mcp_tool_call",
            ),
            (
                r#"{"type":"item.started","item":{"type":"web_search"}}"#,
                "web_search",
            ),
            (
                r#"{"type":"item.started","item":{"type":"collab_tool_call"}}"#,
                "collab_tool_call",
            ),
            (
                r#"{"type":"item.completed","item":{"type":"todo_list"}}"#,
                "todo_list",
            ),
            (r#"{"type":"tool.called"}"#, "tool.called"),
            (r#"{"type":"item.started"}"#, "an item without a type"),
            // A name is shown cleaned and short.
            (
                r#"{"type":"item.started","item":{"type":"<b>x</b>"}}"#,
                "(bxb)",
            ),
        ] {
            let err = check_event(line.as_bytes()).unwrap_err();
            assert!(err.contains(named), "{line}: {err}");
        }
        // Dropped events can't be checked.
        let lagged = r#"{"type":"item.completed","item":{"type":"error","message":"in-process app-server event stream lagged; dropped 3 events"}}"#;
        assert!(
            check_event(lagged.as_bytes())
                .unwrap_err()
                .contains("dropped")
        );
        for not_an_event in ["Reading prompt", "[1,2]", r#"{"no":"type"}"#] {
            let err = check_event(not_an_event.as_bytes()).unwrap_err();
            assert!(err.contains("doesn't recognise"), "{not_an_event}: {err}");
        }
    }

    fn output(lines: &[&str]) -> Vec<u8> {
        lines.join("\n").into_bytes()
    }

    #[test]
    fn reads_the_last_message_and_codexs_own_errors() {
        let ok = output(&[STARTED, CODE_MODE_OFF, ANSWER, COMPLETED]);
        assert_eq!(
            parse(&ok, b"WARNING: approvals", Some(0)).unwrap(),
            "Because."
        );

        // Commentary on the way is never the answer, even when it comes last.
        let two = output(&[
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"First.","phase":"commentary"}}"#,
            ANSWER,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"Then.","phase":"commentary"}}"#,
            COMPLETED,
        ]);
        assert_eq!(parse(&two, b"", Some(0)).unwrap(), "Because.");

        // Interrupted, or disconnected: no turn.completed and a non-zero
        // exit. What was written on the way isn't shown as an answer.
        let interrupted = output(&[
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"Looking at it.","phase":"commentary"}}"#,
        ]);
        assert_eq!(
            parse(&interrupted, b"", Some(1)).unwrap_err(),
            "Codex ended without an answer (exit code 1)"
        );
        let cut = output(&[ANSWER]);
        assert_eq!(
            parse(&cut, b"Error: stream closed\n", Some(1)).unwrap_err(),
            "Codex ended before its answer was finished (exit code 1): Error: stream closed"
        );
        // A completed turn with a non-zero exit isn't a success either.
        let odd = output(&[ANSWER, COMPLETED]);
        assert!(parse(&odd, b"", Some(1)).is_err());

        let failed = output(&[
            ANSWER,
            r#"{"type":"turn.failed","error":{"message":"usage limit reached"}}"#,
        ]);
        assert_eq!(
            parse(&failed, b"", Some(1)).unwrap_err(),
            "Codex: usage limit reached"
        );

        // An error event counts only without an answer: Codex reports
        // retries that end well as errors too.
        let retried = output(&[
            r#"{"type":"error","message":"Reconnecting… 1/5"}"#,
            ANSWER,
            COMPLETED,
        ]);
        assert_eq!(parse(&retried, b"", Some(0)).unwrap(), "Because.");
        let lost = output(&[r#"{"type":"error","message":"stream disconnected"}"#]);
        assert_eq!(
            parse(&lost, b"", Some(1)).unwrap_err(),
            "Codex: stream disconnected"
        );

        let empty = output(&[
            r#"{"type":"item.completed","item":{"type":"agent_message","text":" "}}"#,
            COMPLETED,
        ]);
        assert!(
            parse(&empty, b"", Some(0))
                .unwrap_err()
                .contains("empty answer")
        );
    }

    #[test]
    fn says_what_to_do_when_codex_ends_without_an_answer() {
        // Without a sign-in, as Codex 0.177.4 says it with an empty HOME.
        let signed_out = b"Error: Not logged in. Run `codex login` or set CODEX_API_KEY.\n";
        assert_eq!(parse(b"", signed_out, Some(1)).unwrap_err(), NOT_SIGNED_IN);
        // An older Codex, without one of the features.
        let old = b"Error: Unknown feature flag: code_mode_host\n";
        assert_eq!(parse(b"", old, Some(1)).unwrap_err(), UNKNOWN_FEATURE);

        // The model is gone (0.177.4's words): the card says to update ClueDiff.
        let gone = output(&[
            r#"{"type":"turn.failed","error":{"message":"The 'gpt-6.2-sol' model is not supported when using Codex with a ChatGPT account."}}"#,
        ]);
        let err = parse(&gone, b"", Some(1)).unwrap_err();
        assert!(
            err.starts_with("Codex: The 'gpt-6.2-sol' model is not supported"),
            "{err}"
        );
        assert!(err.ends_with(MODEL_GONE), "{err}");
        // Its own error line, not the warnings before it.
        let other = b"WARNING: This thread is configured to ask a human.\n- To review\nError: unexpected argument '--x'\n\nUsage: codex exec\n";
        assert_eq!(
            parse(b"", other, Some(2)).unwrap_err(),
            "Codex ended without an answer (exit code 2): Error: unexpected argument '--x'"
        );
        assert_eq!(
            parse(b"", b" boom \n", None).unwrap_err(),
            "Codex ended without an answer (no exit code): boom"
        );
        assert_eq!(
            parse(b"", b"", Some(1)).unwrap_err(),
            "Codex ended without an answer (exit code 1)"
        );
    }
}
