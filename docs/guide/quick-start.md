# Quick start

Your first review, from the download to the first question about a change.

1. **Install ClueDiff.** Download it from [cluediff.com](https://cluediff.com), and drag it to
   the **Applications** folder before you open it. More in
   [Install and first launch](install.md).
2. **Open the folder your agent works in.** Press **Open repository…** and pick the
   repository's folder, or the worktree the agent works in. More in
   [Open a repository](open-a-repository.md).
3. **Check A and B, above the diff.** A is before: your `main` branch, at the start. B is
   after: the folder you opened, with the changes that aren't committed yet. More in
   [Choose A and B](compare.md).
4. **Go through the files.** Click the first one in the **Files** list, then press the Down
   arrow to move to the next. Each opens with A on the left and B on the right. More in
   [The files](files.md) and [Read a diff](diff.md).
5. **Ask why.** Select the lines you don't understand, press **Ask why**, then **Ask Claude
   Code** or **Ask Codex**. Only then are they sent, to your own agent:
   [What Ask why sends](what-ask-why-sends.md) lists everything. The answer is a likely
   reason, not a fact. More in [Ask why](ask-why.md).
6. **Let your agent open ClueDiff.** In **ClueDiff → Use with Claude Code / Codex…**, press
   **Install command**, then **Install plugin** for your agent. From its next session you can
   write "open this in ClueDiff". More in [Use with Claude Code](claude-code.md) and
   [Use with Codex](codex.md).

You can leave ClueDiff open while the agent works: it only reads, and the list of files
[refreshes on its own](refresh.md).

Something doesn't work? Look for the message you see in
[When something doesn't work](troubleshooting.md).
