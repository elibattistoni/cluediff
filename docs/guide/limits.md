# Limits

## Steps

1. **Check your system.** ClueDiff runs on macOS, on Apple Silicon. Linux is next:
   [Features by system](features-by-system.md) says what it will have.
2. **Expect big files to be skipped.** Files over 5 MiB and binary files aren't shown as text. Line
   counts show for the first 300 changed files at most.
3. **Give a huge repository a moment.** On one the size of Rust's, the first comparison took 2.6 to
   4.4 seconds on an Apple M3, with its files already read once by macOS.

## All the limits

- **macOS only,** on Apple Silicon. Linux is next: see
  [Features by system](features-by-system.md).
- **Ask why is a preview:** how it works may change in later versions. See
  [Ask why](ask-why.md#why-it-says-preview).
- **Coming next:** [Pull requests](pull-requests.md) work with GitHub only, without comments,
  approving or merging. The list holds the newest 100 open ones and the 30 closed ones
  updated last.
- **Very large repositories and long histories are slower.** Each comparison reads every
  file of a worktree side. Measured on an Apple M3 with a repository the size of Rust's,
  its files already read once by macOS: 2.6 to 4.4 seconds for the first comparison,
  about 3 seconds for a refresh. The first read off the disk wasn't measured. History
  loads 200 commits at a time, and each load takes longer as the history grows: a
  fraction of a second at tens of thousands of commits, several seconds at a million.
- **Line counts** show for the first 300 changed files at most, and not for binary,
  very large or unreadable files.
- **Files over 5 MiB** and binary files aren't shown as text.
- **The Claude Code button and skill** are checked in a terminal and in the Claude
  desktop app, not yet in VS Code.
