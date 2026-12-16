# Limits

- **macOS only,** on Apple Silicon. Linux is next.
- **Ask why is a preview:** how it works may change in later versions. See
  [Ask why](ask-why.md#why-it-says-preview).
- **Coming next:** [Pull requests](pull-requests.md). Until then, their icon in the left
  panel is greyed out. They will work with GitHub only, without comments, approving or
  merging, and list the newest 100 open ones and the 30 closed ones updated last.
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
