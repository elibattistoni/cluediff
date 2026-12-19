# Opening ClueDiff from Codex

CD-396, checked 12 Dec 2026 against the installed Codex CLI 0.177.3 and
[its matching source](https://github.com/openai/codex/tree/rust-v0.177.3).

## Decision

Keep the existing `cluediff` command. Codex CLI has no supported equivalent of
Claude Code's persistent button above the prompt. Use `!cluediff .`, an explicit
worktree path, or ask Codex to open it. In the ChatGPT app, a project action can
open a worktree attached to the chat. The menu path and launch were checked by
hand for CD-397.

**Names in the app and public copy** (decided 14 Dec 2026, CD-418): **Codex** is
the agent, **Codex CLI** runs it in a terminal, and the desktop app where Codex
chats run is **the ChatGPT app**. Not "ChatGPT desktop" or "the Codex app": OpenAI's
separate Codex app for macOS (February 2026) is gone, and its chats moved into the
ChatGPT app.

CD-401 packages the public skill that picks the worktree. See
[Open from Codex](../README.md#open-from-codex) for installation and updates.

## What the Claude Code plugin needs

`claude-code-plugin/hooks/register.tsx` subscribes to edits and session events,
remembers the last edited worktree, reads its branch and changed-file count, and
uses `ui.render` for `AbovePrompt` to render a `Button`. Its `onPress` callback
runs `cluediff` directly. A matching Codex integration needs both the persistent
display and a user-triggered launch callback.

## Codex alternatives

| Surface or mechanism | What it provides | Limit for ClueDiff |
| --- | --- | --- |
| CLI plugins | Skills, MCP connections, lifecycle hooks and display metadata | No above-prompt component or launch callback in the plugin manifest |
| CLI `!` shell mode | Runs the user's command directly in the session's local environment | Give the worktree explicitly when it differs from the session's folder |
| CLI custom status line | An experimental MCP provider can show branch/count text, badges and HTTP(S) links | No button node or shell action; app and file URL schemes are rejected |
| Lifecycle hooks | Can run a command after an event | Automatic launch, rather than a user pressing a button |
| Skill | Can tell the model how to choose a worktree and run `cluediff` | Uses a model turn and its normal tool permissions |
| Desktop project action | Runs a script for the chat from its Environment menu | Set per project. It follows the chat’s working directory. |
| IDE extension | The shell command can be requested through the agent | No supported equivalent button API found; plugins aren't supported there |

The custom status line is **not just plain text**: it supports web hyperlinks.
That doesn't make it a command button. An HTTP link to a local helper service or
a web page that redirects to an app would add a service/browser dependency and
would still need separate design and verification. It isn't a direct Codex launch
API, and this task doesn't add one.

## Evidence

- [Plugin packaging](https://developers.openai.com/plugins/build/plugins) documents
  skills, MCP servers, hooks and interface metadata. The
  [0.177.3 manifest types](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/plugin/src/manifest.rs)
  contain no UI render hook or button callback. A composer icon is plugin metadata.
- [CLI input submission](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/tui/src/chatwidget/input_submission.rs)
  explicitly routes a leading `!` to a user shell command instead of the model.
  [User shell execution](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/core/src/tasks/user_shell.rs)
  uses the local environment's working directory, `SandboxType::None` and a disabled
  permission profile. Its command/result is retained in conversation history, so
  "without asking the model" doesn't mean hidden from later model context.
- [The bundled status line guide](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/skills/src/assets/samples/create-statusline/SKILL.md)
  and [TypeScript contract](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/skills/src/assets/samples/create-statusline/references/statusline.d.ts)
  list the supported elements and the displayed thread's `workspace.cwd` input.
  [UI tree validation](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/tui/src/ui_tree.rs)
  restricts link destinations to absolute HTTP(S) URLs and has no button element.
- [The changelog](https://learn.chatgpt.com/docs/changelog) records custom MCP
  status line selection in 0.171.0 on 20 Nov 2026. `codex features list` in the
  installed 0.177.3 reports `tui_extensions_statusline` as experimental and false.
- [Local environments: Actions](https://learn.chatgpt.com/docs/environments/local-environment#actions)
  documents top-bar scripts in the desktop app's integrated terminal, with
  configuration stored under the project's `.codex` folder. It doesn't establish
  the launch directory for an action when a chat uses another worktree.
- [Supported plugin surfaces](https://learn.chatgpt.com/docs/plugins) explicitly
  excludes the IDE extension.

## Hand checks and remaining limits

Ran the installed CLI in a PTY with an empty temporary `CODEX_HOME`, an empty
scratch workspace, and a dummy local model endpoint. No account credentials were
copied and no model was needed for these commands.

1. `codex --version`: `codex-cli 0.177.3`.
2. `!printf 'CD396 shell cwd: %s\n' "$PWD"` printed the scratch workspace path.
3. Ran the existing `scripts/cluediff` with an explicit real worktree path through
   `!` shell mode, using a temporary fake app folder and an `open` stub. The stub
   received exactly `-a`, the fake app path, and the requested worktree path;
   the launcher printed `Sent to ClueDiff: <worktree>` and exited successfully.
4. `/statusline`, with the experimental feature off, opened the built-in item
   picker. Cancelled without saving settings.

That initial launch check used a stub. A subsequent live check used the installed
ClueDiff app after Elisa approved the launches. No hook or plugin was installed,
and the CLI used temporary configuration without account credentials.

| Live check | Result |
| --- | --- |
| Start Codex CLI in the task worktree, then enter `!cluediff .` | The launcher sent the task worktree; ClueDiff saved that path as its active repository |
| Run `!cd` to another folder, then `!pwd` in the same CLI session | The session directory stayed at the task worktree |
| Start another CLI session in the original repository; run a Git command targeting the task worktree with `-C`, then `!cluediff .` | ClueDiff saved the original repository as active, not the worktree targeted by the previous command |
| Ask this agent to open the task worktree | The agent ran `cluediff` with its absolute path from the original repository; ClueDiff saved the task worktree as active |
| Ask this agent to open the task worktree's `README.md` | The launcher accepted the absolute file path; ClueDiff kept the task worktree active; Elisa confirmed the correct worktree and README selected |

The three launch cases (CLI `!cluediff .`, agent opening a worktree, agent opening
a file) were repeated at Elisa's request with the same command and active-worktree
results. The active-worktree checks read only `shownRepo` from ClueDiff's saved
settings; they do not prove which file the UI selected. Native UI inspection could
not start (`Sky Computer Use native pipe startup failed`); Elisa then visually
confirmed the correct worktree and README after the repeated file launch.
Terminal hyperlink interaction and the IDE remain untested.

The practical distinction: `!cluediff .` follows the CLI session directory; an
agent asked in words can choose the task's actual worktree or file and pass its
absolute path. Merely running commands against another worktree does not change `.`.

## Desktop action

For a known file or worktree the shared skill launches directly. Codex can request
permission on that command. A separate chat question is needed only if the target
is ambiguous or the user's rules require it. Keep approval policy out of the plugin.
When testing a release, record the number of chat and command prompts separately
for one changed file and for the whole worktree. Check that a denial stops the launch.

For the chat's own folder, an Environment action skips the model altogether.
The [shortcut reference](https://learn.chatgpt.com/docs/app/commands) lists **Run
environment action 1** for environments with a primary action. The menu test below
didn't verify shortcut ordering across projects. The panel suggests trying the shortcut
when the menu lists only Open in ClueDiff, so users can avoid running an unrelated action.

On 12 Dec 2026, a manual test ran **Open in ClueDiff (test)** in a detached Worktree chat
with two uncommitted edits using the ChatGPT app 26.1209.22210 on macOS. ClueDiff
opened that chat’s worktree. The menu was **chat header sliders → Detached worktree
→ Environment**. The documented **⌘⇧D** default opened the microphone on the test Mac,
so the README points users to the shortcut editor.

On 18 Dec 2026, the macOS shortcut editor listed the reference’s **Run environment
action 1** as **Environment action 1** under **Coding**.
With **Open in ClueDiff** as the project’s only action, a custom shortcut
worked after updating the ChatGPT app. This check didn't establish a minimum version.

The test used a project environment file. If your project already has
`.codex/environments/environment.toml`, add the action to the existing file. For a
project without an environment file, create one at that path:

```toml
version = 1
name = "My project"

[setup]
script = ""

[[actions]]
name = "Open in ClueDiff"
icon = "run"
command = 'cluediff "$PWD"'
```

The [configuration format](https://github.com/openai/plugins/blob/main/plugins/build-macos-apps/skills/build-run-debug/references/run-button-bootstrap.md#codexenvironmentsenvironmenttoml)
is project-local. Codex’s [integrated terminal](https://learn.chatgpt.com/docs/integrated-terminal)
is scoped to the chat’s project or worktree. The launcher currently runs on macOS.
Codex supports platform-specific action commands for future Linux and Windows launchers.

## Open with

The desktop [custom file handler](https://learn.chatgpt.com/docs/config-file/config-advanced#add-custom-file-handlers)
is a user setting. The Environment action above belongs to a single project.
On macOS, the panel and **Turn on** check for the default user folder
(`~/.codex`) independently of the plugin. A missing `config.toml` is fine.
Only if the folder is missing do they look for a usable Codex CLI, so an
existing CLI installation can still set up its first profile. With neither,
the box stays hidden and the command refuses to create a profile. Only the
plugin needs the CLI and the shared command.

**Which profile (CD-419, 17 Dec 2026).** The [Codex home resolver](https://github.com/openai/codex/blob/main/codex-rs/utils/home-dir/src/lib.rs)
uses `CODEX_HOME` when set and defaults to `~/.codex`. The installed macOS
ChatGPT app (26.1212.41730, `resolveCodexHome` in its bundled `app.asar`)
also checks its own environment before falling back to that folder. On the
test Mac the session had no override and the ClueDiff entry was in the
default user config. Separately launched apps can have different environments.
ClueDiff can't infer the ChatGPT app's override from its own, so it writes
only the documented default user file and names it in **Details**.

- The plugin installer runs the two commands shown in the panel in an empty
  directory with the user's home and the system path. It reads `installed` from
  `codex plugin list --json` and checks the full plugin ID and enabled flag.
  Codex can print a line of private settings on a parse error, so the panel
  shows a short explanation and leaves detailed diagnostics in Terminal.
- **Turn on** (the panel's Open with → ClueDiff box) adds `[desktop.custom_file_handlers.cluediff]` in
  the default user profile. The label is ClueDiff. The absolute command points to
  the bundled launcher. Codex passes the selected path as its argument. The
  32 px app icon is embedded as a PNG data URL because an absolute icon path
  failed to render in the native menu during the macOS check.
- `src-tauri/src/codex_handler.rs` validates the TOML before and after appending
  the entry. Existing text and comments stay intact. The same entry is a no-op.
  Conflicting entries, linked files and invalid settings are left alone.
  A different embedded PNG from an older release is fine. If you move ClueDiff,
  check which copy the handler points to before removing that table and
  enabling the entry again.
- The app writes a private temporary file, checks for intervening edits and
  renames it into place. This replaces the file with a new one owned by the
  current user with owner-only permissions (0600). Custom access rules and
  extended attributes on the original file do not carry over. Other editors
  can still write between the check and rename. Avoid simultaneous edits
  during setup.

### Desktop verification

On a clean signed-in macOS profile with Codex, run a test build from Applications.
Use the release tag matching the build for the plugin check.

Also run step 2 on a profile with just the ChatGPT app. Open Codex once,
then verify that **Turn on** is available while **Install plugin** is absent.
Clearing `PATH` alone doesn't simulate this if Codex is in a Homebrew folder
or `~/.local/bin`, since ClueDiff checks those paths directly.

1. Install the shared command and Codex plugin. In a new Codex session, ask
   "open this in ClueDiff" and confirm the chat's worktree opens.
2. Turn on Open with and reopen the ChatGPT app. In Review, right-click a changed file,
   confirm the ClueDiff icon in **Open with**, and select it. Verify the selected
   file's diff in ClueDiff. Repeat with a different file in a second local project.
3. Reopen setup. Check that the entry is enabled once and other settings remain.
   Check the agent sections with only Claude Code and only Codex installed.
