# Works with Claude Code and Codex

What works with which agent, where, and what it needs.

## Steps

1. **Find your agent's column.** Most features work with both. Only Claude Code has the button above
   the prompt, and only the ChatGPT app has **Open with** and the Environment action.
2. **Using another agent?** Comparing, History and refreshing work with any tool that changes files.
   What **Copy for agent** copies can be pasted into any agent.

## Feature by feature

| Feature | Claude Code | Codex | Where, and what it needs |
| --- | --- | --- | --- |
| [**Ask why**](ask-why.md) | Yes (Sonnet) | Yes (GPT-6.2-Sol) | Inside ClueDiff. Needs the agent installed and signed in; with both, you choose in the card. |
| [Ask why on a pull request](pull-requests.md#ask-why) | Yes | Yes | **Coming next:** inside ClueDiff, for repositories on GitHub. Needs the agent, and the GitHub CLI signed in. |
| [Refreshing on its own](refresh.md) | Yes | Yes | Any agent or tool: ClueDiff watches the files. |
| [The `cluediff` command](terminal-command.md) | Yes | Yes | A terminal on your Mac, or an agent there that can run a command. In Codex CLI, `!cluediff .` |
| [The **Open in ClueDiff** button](claude-code.md#the-open-in-cluediff-button) | Yes | No | Claude Code in a terminal or in the Claude desktop app. Needs the plugin and the command. Codex doesn't offer a way to add one. |
| "Open this in ClueDiff" ([Claude Code](claude-code.md#ask-claude-code), [Codex](codex.md#ask-codex)) | Yes | Yes | Claude Code in a terminal or in the Claude desktop app; Codex CLI and the ChatGPT app. Needs the plugin and the command. |
| [**Open with → ClueDiff**](codex.md#open-with--cluediff-in-the-chatgpt-app) | — | Yes | The ChatGPT app, on one changed file that exists. Needs ClueDiff in Applications. Turn it on in ClueDiff for the default Codex profile. No Codex CLI, command or plugin needed. |
| [The Environment action](codex.md#open-the-whole-worktree-from-a-chat-in-the-chatgpt-app) | — | Yes | The ChatGPT app, the whole worktree of a chat. Needs only the command. |
| Setup from ClueDiff's menu | Yes | Yes | **ClueDiff → Use with Claude Code / Codex…**: the command, each plugin, **Open with**. |
| [**Copy for agent**](ask-why.md#copy-for-agent) | Yes | Yes | Any agent, in a terminal or an app: you paste the text. |

**Not checked yet:** Claude Code's button and skill in VS Code.

This is on macOS. [Features by system](features-by-system.md) says what is planned for Linux.
