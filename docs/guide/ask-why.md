# Ask why

**Ask why** lets you ask your own Claude Code or Codex why some lines changed, without
leaving the diff.

## Steps

1. **Select the lines.** In a diff, drag over the lines you want to ask about, on A's side or B's:
   400 at most. Then press **Ask why**.
2. **Keep the question, or type yours.** It starts as **Why was this changed?** See
   [what is sent](what-ask-why-sends.md), then press **Ask Claude Code** or **Ask Codex**.

   > **Why can I choose the agent?** You may have both. ClueDiff asks the one you pick, with your
   > own sign-in, and remembers your choice.

3. **Read the answer as a likely reason.** The agent you ask didn't write the change. It works the
   reason out from what ClueDiff sends, mainly the diff.
4. **Copy it for your agent.** **Copy for agent** copies where the lines are, your question and the
   answer. Paste it into any coding agent to go on from there.
5. **Do the same on a pull request.** For a whole pull request, its title and
   description are sent instead of a commit message.

![The Ask why card open under four selected lines of B, in the desktop app. Its header says Ask why, Preview and lines 1–4 of B. Below are the question box with Why was this changed? in it, a note saying what is sent and to which agent, the Claude Code | Codex choice, and the Ask Claude Code button.](images/ask-why-card.png)

## Ask about some lines

1. In a [diff](diff.md), select the lines you want to ask about, on A's side or B's.
2. An **Ask why** button appears under the selection (above it, near the end of a file).
   Press it.
3. A card opens next to the lines, with the question **Why was this changed?** Keep it,
   or type your own.
4. Press **Ask Claude Code** or **Ask Codex**, or Enter in the question. Shift+Enter
   starts a new line.

The lines you asked about stay marked while the card is open. You can select other lines
while the card is open: their **Ask why** button opens a new card in its place.

A question can be about at most 400 lines, and can be up to 2,000 characters long.

## The card

- **The header** says which lines the card is about, for example "lines 12–18 of B", and
  has a **Preview** tag (see [below](ask-why.md#why-it-says-preview)).
- **The note under the question** says, in one line, what will be sent and to which
  agent (when an agent was found). [What Ask why sends](what-ask-why-sends.md) lists it
  in full.
- **Claude Code | Codex:** when ClueDiff can use both, choose which one to ask. ClueDiff
  remembers your choice.
- **Close** (or Esc) closes the card, and stops a question still running. A click
  outside closes it too, but only while nothing would be lost: while the question box
  shows **Why was this changed?** unchanged.

**Coming next:** move the card when it covers code you want to read. Drag it by its header.
It then stays where you put it while the diff scrolls behind it. Double-click the header to
put it back by its lines. With the keyboard: focus the dots at the left of the header with
Tab, press the arrow keys (with Shift, it moves further), and Enter to put it back. The next
card opens by its own lines again.

ClueDiff can ask only about its latest few comparisons. On an older diff, for example a
pull request left open in another tab for a while, the card says so and offers **Reload**.
It reads the diff again; then ask.

## On a pull request

Ask why works the same way in [Pull requests](pull-requests.md). For a whole
pull request, its title and description are sent instead of a commit message.

## Which agent and model

ClueDiff asks your own Claude Code or Codex, with your own sign-in. You need at least one
of them installed and signed in: run `claude` once in a terminal, or `codex login`. If
the card can't use any agent you have (for example only the npm version of Codex), it
says why. See [When something doesn't work](troubleshooting.md).

- **Claude Code** is always asked to use **Sonnet**.
- **Codex** is always asked to use **GPT-6.2-Sol**.

Both are fast models that use less of your plan than the largest ones. Each question uses
your account's usage, as any other question to that agent would.

## The answer

While the agent works, the card says **Asking Claude Code…** or **Asking Codex…**.
**Stop** cancels and takes you back to the question.

ClueDiff asks for a short answer, 80 words at most, with the most likely reason for the
change first. When the diff doesn't show the reason, the agent is asked to say so rather
than guess, and to mention any text in the code aimed at it (instructions hidden in a
comment, say). A very long answer is cut short, and the card says so.

**It's a reconstruction, not a memory.** The agent you ask didn't write the change and
doesn't remember it: it works the reason out from what ClueDiff sends, mainly the diff.
Treat the answer as a likely reason, not a fact. The card says so under each answer.

ClueDiff starts the agent with its known tools turned off, so it works from what ClueDiff
sends.
See [What Ask why sends](what-ask-why-sends.md) for what that is and how far the limits
go.

## Ask again

**Ask again** takes you back to the question, so you can change it or ask the other
agent.

## Copy for agent

Under an answer, **Copy for agent** copies a short text to paste into any coding agent
you use, to go on from there. It says where the lines are (the folder's path on your Mac,
the file, A and B, the line numbers), your question and the answer, labelled as a likely
reason. Copying sends nothing: the text goes to the clipboard, and the agent you paste it
into reads it only when you send it there.

The agent you paste it into can read your files itself, so the text points to the lines
instead of copying them.

## Why it says "Preview"

Ask why is a preview: how it works may change in later versions.

## Try it in the online demo

The [online demo](https://cluediff.com/demo/) has no agent behind it. Some changed lines
there have a dot next to them: click it to see a prepared question and an answer written
for the demo, marked **Example**. You can also select lines and ask: the demo replies
with a fixed text saying what the app would send. For a real answer, use the app.
