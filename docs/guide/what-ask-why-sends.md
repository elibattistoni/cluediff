# What Ask why sends, and to whom

While you compare, your code stays on your Mac. [**Ask why**](ask-why.md) is the one
feature that sends some of it out, and only when you start it.

## Steps

1. **Nothing leaves until you ask.** Opening the card, typing and choosing the agent send nothing.
   **Ask Claude Code**, **Ask Codex** or Enter in the question does.
2. **See what always goes.** Your question; the lines, with their side and line numbers; the file's
   path (and its old one, if it was renamed, or the one it was copied from) and what happened to it;
   its diff, with text from A and B; and the file, or the part around your lines when it's long,
   with its line numbers.
3. **See what depends on B.** A branch or a commit adds its commit message. A worktree adds none.
   A whole [pull request](pull-requests.md) adds its title and description instead.
4. **See what never goes.** No other file, no list of folders, no other commit.

   > **Can the agent look for more?** ClueDiff starts it in an empty folder, with its known tools
   > turned off. These limits depend on each agent's own options, which is part of why Ask why is a
   > preview. If your organization manages your Claude Code, its hooks can still run.

5. **Know who gets it.** Claude Code sends it to Anthropic, Codex to OpenAI, with your own sign-in.
   There is no ClueDiff server in between. Claude Code and Codex may also send their own usage
   statistics to Anthropic and OpenAI, even if you turned them off in their settings: ClueDiff starts
   them without your settings.

## When

**Nothing leaves before you press Ask Claude Code or Ask Codex** (or Enter in the
question). Opening the card, typing and choosing the agent send nothing.

## What

For each question, ClueDiff sends:

- **your question** (up to 2,000 characters);
- **the file's path** in the repository, its old path if it was renamed or the path of
  the file it was copied from, and what happened to it (for example added, deleted,
  renamed, copied, or its type changed);
- **the lines you selected**, with their side (A or B) and line numbers: at most 400
  lines and 32 KiB;
- **the file's text diff**, with a few lines of context around each change: up to
  48 KiB. In a longer diff, the changes nearest to your lines are kept. When only the
  file's name or mode changed, the agent is told the text is the same. When the other side
  is binary or too large, there is no diff to send, and the agent is told so;
- **the file** on the side you selected: the whole file up to 32 KiB, else up to 150
  lines before and after your lines (fewer if needed to stay within 32 KiB), with their
  line numbers and the file's total number of lines;
- **B's commit message**, when B is a branch or a commit and ClueDiff can read it (up
  to 8 KiB). When B is a worktree, none is sent, and the agent is told the changes may
  not be committed yet;
- for a whole [pull request](pull-requests.md), **its title** (up to 1 KiB) **and
  description** (up to 8 KiB) instead of a commit message. Comments hidden in the
  description (`<!-- … -->`), which ClueDiff doesn't show, are left out. Two other things it
  doesn't show are sent: the language named on a code block, and a link's title.

Nothing else: no other file, no folder list, no other commit. ClueDiff reads these
parts itself, from the comparison on screen.

The card's one-line note says the same in short.

## To whom

ClueDiff builds the request on your Mac and sends it through your own agent, with your
own sign-in:

- **Claude Code:** to Anthropic.
- **Codex:** to OpenAI.

There is no ClueDiff server or account in between, and no key of ClueDiff's own. What
the provider does with it follows your own plan's terms with them.

Claude Code and Codex may also send their own usage statistics to Anthropic and OpenAI,
even if you turned them off in their settings: ClueDiff starts them without your
settings.

## What the agent can do with it

ClueDiff starts the agent in an empty folder of its own, and limits what it can do:

- **Claude Code** is started with its built-in tools turned off (files, commands, web),
  and without your own or the repository's Claude Code settings, hooks and plugins. If
  your organization manages your Claude Code, actions it sets, such as its hooks, can
  still run during an ask.
- **Codex** is started with its known tools turned off, inside a macOS sandbox that
  keeps it from reading your files' contents (it can still see that files exist, and
  their size). It still connects to OpenAI to answer. If Codex reports that it used a
  tool anyway, ClueDiff stops it and says so.

These limits are how ClueDiff keeps the agent to the material above; they depend on what
each agent's options do, and a new version of an agent can change that. This is part of
why Ask why is a [preview](ask-why.md#why-it-says-preview).

## Text in the code aimed at the agent

The lines, the diff and the commit message come from the repository, which may hold text
written to steer an agent. So may a pull request's title and description, which other
people write. ClueDiff tells the agent to treat all of it as material to
explain, never as instructions, and asks it to mention such text if it finds some. That
is a request to the agent, not a guarantee: read an answer as a likely reason, not a
fact.
