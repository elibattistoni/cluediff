# Platforms

One codebase and one version number, with a separate package per system (decided on 15 Dec
2026, CD-428). Users of one system must not pay, in quality, speed or reliability, for
support of another, so:

- Each system is released when ClueDiff is good enough there; no release waits for another
  system.
- The feature lists may differ: what can't be made safe or good on a system is left out
  there.
- Code, dependencies and bundled files for one system are built only for it: `cfg` modules,
  target-specific dependencies in `Cargo.toml`, a Tauri configuration file per system.
- A feature is removed, or kept to one system, when that clearly improves the app for the
  users of the others.

The systems:

- **macOS:** the first release (R1.0).
- **Linux:** next (R1.1), after R1.0: one `.deb` for Ubuntu 26.04 (x86-64; Ubuntu 24.04's git
  is too old). It shares the Unix code paths, and their security checks, with macOS. It has
  the whole viewer and Ask why with Claude Code; not Codex (no system sandbox for it yet,
  see "Ask why" in [architecture.md](architecture.md)), the `cluediff` command or the "Use with Claude Code /
  Codex" panel. Whether it gets pull requests isn't decided yet (16 Dec 2026).
- **Windows: paused** (10 Dec 2026). Every security check in the git core needs its own
  Windows version, and the remaining Windows work (temp folder owner check, ClueDiff's own
  folder picker, installer, signing, checks by hand on a Windows machine) is waiting for
  demand. A Windows build stops with a compile error (`src-tauri/src/lib.rs`), so no build
  ships without that work. The Windows code already written (`cfg(windows)`, mainly in
  `git/disk.rs` and `process.rs`) stays but is no longer built or tested in CI; the
  Windows notes in these docs describe it as it was when CI last tested it: the git tag
  `windows-last-tested` marks that commit. To bring
  Windows back: remove the compile error, add `windows-latest` to the CI matrix, fix what
  fails, then finish the open Windows tasks.
