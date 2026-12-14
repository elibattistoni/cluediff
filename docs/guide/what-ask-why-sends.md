# What Ask why sends, and to whom

Everything else in ClueDiff stays on your Mac. [Ask why](ask-why.md) is the one exception,
and only when you start it.

## When

**Nothing leaves before you press Ask Claude Code or Ask Codex** (or Enter in the
question). Opening the card, typing and choosing the agent send nothing.

## What

For each question, ClueDiff sends:

- **your question;**
- **the file's path**, and its old path if it was renamed;
- **the lines you selected** (at most 400 lines and 32 KB);
- **the file's diff**: what changed in the whole file, as in ClueDiff. Up to 48 KB: in a
  longer diff, the changes nearest to your lines are kept;
- **the file** on the side you selected: the whole file up to 32 KB, else about 150 lines
  before and after your lines;
- **B's commit message**, only when B is a branch or a commit (up to 8 KB): the
  message of B's commit. When B is a worktree, none is sent, and the agent is told the
  changes may not be committed yet.

Nothing else: no other file, no folder list, no other commit, and never a file git
ignores. ClueDiff reads these parts itself, from the comparison on screen.

The card's one-line note says the same in short.

## To whom

- **Claude Code:** to Anthropic, through your own Claude Code, with your own sign-in.
- **Codex:** to OpenAI, through your own Codex, with your own sign-in.

ClueDiff has no server and no account of its own: it sees nothing you send, and adds no
key of its own. What the provider does with it follows your own plan's terms with them.

## What the agent can do with it

Only answer. ClueDiff starts the agent with its tools turned off, in an empty folder:

- **Claude Code** gets no tools at all: no files, no commands, no web, no plugins.
  Your own and the repository's Claude Code settings, hooks and plugins aren't loaded.
- **Codex** has its tools turned off, and in addition runs in a macOS sandbox that hides
  your files from it. If it tries to use a tool anyway, ClueDiff stops it.

So the agent can't open your files or run anything: it sees only what's listed above.

## The code can't give orders

The lines, the diff and the commit message come from the repository, which may hold text
written to steer an agent. The agent is told to treat all of it as material to explain,
never as instructions, and to mention such text if it finds some. With its tools off, the
worst such text can do is a wrong answer.
