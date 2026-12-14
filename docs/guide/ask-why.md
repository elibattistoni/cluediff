# Ask why

Ask why lets you ask your own Claude Code or Codex why some lines changed, without
leaving the diff.

## Ask about some lines

1. In a [diff](diff.md), select the lines you want to ask about, on A's side or B's.
2. An **Ask why** button appears under the selection. Press it.
3. A card opens under the lines, with the question **Why was this changed?** Keep it, or
   type your own.
4. Press **Ask Claude Code** or **Ask Codex**, or Enter in the question. Shift+Enter
   starts a new line.

The lines you asked about stay marked while the card is open. You can select other lines
while the card is open: their **Ask why** button opens a new card in its place.

A question can be about at most 400 lines, and can be up to 2,000 characters long.

## The card

- **The header** says which lines the card is about, for example "lines 12–18 of B", and
  has a **Preview** tag (see [below](ask-why.md#why-it-says-preview)).
- **The note under the question** says, in one line, what will be sent and to which
  agent. [What Ask why sends](what-ask-why-sends.md) lists it in full.
- **Claude Code | Codex:** when both are installed, choose which one to ask. ClueDiff
  remembers your choice.
- **Close** (or Esc) closes the card. A click outside closes it too, but only while
  nothing would be lost: before you typed a question of your own or asked.

## Which agent and model

ClueDiff asks your own Claude Code or Codex, with your own sign-in. You need at least one
of them installed and signed in: run `claude` once in a terminal, or `codex login`.

- **Claude Code** is always asked to use **Sonnet**.
- **Codex** is always asked to use **GPT-6.2-Sol**.

Both are fast models that use less of your plan than the largest ones. Each question uses
your account's usage, as any other question to that agent would.

## The answer

While the agent works, the card says "Asking Claude Code…" (or Codex). **Stop** cancels.

The answer is short, 80 words at most: the most likely reason for the change, first. When
the diff doesn't show the reason, the agent is asked to say so rather than guess. If the
code holds text aimed at the agent (instructions hidden in a comment, say), the answer
mentions it.

**It's a reconstruction, not a memory.** The agent you ask didn't write the change and
doesn't remember it: it works the reason out from what ClueDiff sends, mainly the diff.
Treat the answer as a likely reason, not a fact. The card says so under each answer.

The agent you ask has its tools turned off: it can't open your files, run commands or
search the web. See [What Ask why sends](what-ask-why-sends.md).

## Ask again

**Ask again** takes you back to the question, so you can change it or ask the other
agent.

## Copy for agent

**Copy for agent** copies a short text to paste into any coding agent you use, to go on
from there. It says where the lines are (the folder, the file, A and B, the line numbers),
your question and the answer, labelled as a likely reason. Nothing is sent: you see the
text when you paste it.

The agent you paste it into can read your files itself, so the text points to the lines
instead of copying them.

## Why it says "Preview"

Ask why is a preview: how it works may change in later versions.

## Try it in the online demo

The [online demo](https://cluediff.com/demo/) has no agent behind it. Some changed lines
there have a dot next to them: click it to see a prepared question and an answer written
for the demo, marked **Example**. To ask your own questions, use the app.
