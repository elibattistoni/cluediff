# Opening ClueDiff from Codex

CD-396, checked 12 Dec 2026 against the installed Codex CLI 0.177.3 and
[its matching source](https://github.com/openai/codex/tree/rust-v0.177.3).
The README's "Open from Codex" section has the user instructions.

## Decision

Keep the existing `cluediff` command. Codex CLI has no supported equivalent of
Claude Code's persistent button above the prompt. Use `!cluediff .`, an explicit
worktree path, or ask Codex to open it. A desktop project action is a separate,
documented alternative, with its working directory still to be checked by hand.

No Codex plugin or background launch hook is needed for this task. A public skill
could help Codex pick a worktree, but is a separate packaging task.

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
| Desktop project action | A named top-bar action runs a script in the integrated terminal | Per-project setup; no verified guarantee that it follows the thread's worktree or last edit |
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
confirmed the correct worktree and README after the repeated file launch. Desktop
actions, terminal hyperlink interaction and the IDE remain untested.

The practical distinction: `!cluediff .` follows the CLI session directory; an
agent asked in words can choose the task's actual worktree or file and pass its
absolute path. Merely running commands against another worktree does not change `.`.
