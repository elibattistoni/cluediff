# Works with Claude Code and Codex

What works with which agent, and where.

| Feature | Claude Code | Codex | Where |
| --- | --- | --- | --- |
| [Ask why](ask-why.md) | Yes (Sonnet) | Yes (GPT-6.2-Sol) | Inside ClueDiff. Needs the agent installed and signed in; with both, you choose in the card. |
| [Refreshing on its own](refresh.md) | Yes | Yes | Any agent or tool: ClueDiff watches the files. |
| [The `cluediff` command](terminal-command.md) | Yes | Yes | Any terminal, and any agent that can run a command. In Codex CLI, `!cluediff .` |
| [The Open in ClueDiff button](claude-code.md#the-open-in-cluediff-button) | Yes | No | Claude Code in a terminal. Codex doesn't offer a way to add one. |
| "Open this in ClueDiff" ([Claude Code](claude-code.md#ask-claude), [Codex](codex.md#ask-codex)) | Yes | Yes | Claude Code in a terminal; Codex CLI and the ChatGPT app. Needs the plugin and the command. |
| [Open with → ClueDiff](codex.md#open-with--cluediff-in-the-chatgpt-app) | — | Yes | The ChatGPT app, on one changed file. |
| [The Environment action](codex.md#open-the-whole-worktree-from-a-chat-in-the-chatgpt-app) | — | Yes | The ChatGPT app, the whole worktree of a chat. |
| Setup from ClueDiff's menu | Yes | Yes | **ClueDiff → Use with Claude Code / Codex…**: the command, each plugin, Open with. |
| [Copy for agent](ask-why.md#copy-for-agent) | Yes | Yes | Any agent, in a terminal or an app: you paste the text. |

**Not checked yet:** Claude Code's button and skill in the Claude desktop app and in VS
Code.
