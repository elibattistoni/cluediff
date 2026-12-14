# Limits

- **macOS only,** on Apple Silicon. Linux is next.
- **Ask why is a preview:** how it works may change in later versions. See
  [Ask why](ask-why.md#why-it-says-preview).
- **Pull requests** come later: their icon in the left panel is greyed out.
- **Very large repositories and long histories are slower.** Each comparison reads every
  file of a worktree side: about 3 seconds for a repository the size of Rust's. History
  loads 200 commits at a time, and each load takes longer as the history grows: a
  fraction of a second at tens of thousands of commits, several seconds at a million.
- **Line counts** show for the first 300 changed files.
- **Files over 5 MiB** and binary files aren't shown as text.
- **The Claude Code button and skill** are checked in a terminal only, not yet in the
  Claude desktop app or VS Code.
