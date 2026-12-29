# Build the macOS app

```sh
npm run tauri build
```

It writes two files under `src-tauri/target/release/bundle/` (about 1.5 minutes on an
Apple Silicon Mac):

- `macos/ClueDiff.app` (about 4.3 MB): the app; drag it to Applications.
- `dmg/ClueDiff_<version>_aarch64.dmg` (about 2.1 MB): a disk image with the app
  (`aarch64` = Apple Silicon). `npm run tauri build -- --bundles app` builds only the app.

A local build is **not signed with a Developer ID and not notarized**, even on a Mac whose
keychain has the certificate: only the build of "Signed build" is. It only carries the ad
hoc signature the linker adds. A build made on your own Mac opens normally. A copy
downloaded or sent from another Mac is blocked the first time, and since macOS 15
right-click → **Open** no longer gets past that: try to open the app once, then go to
System Settings → Privacy & Security and click **Open Anyway** (only for a copy you trust).
To give the app to someone else, use the signed build.

**No home folder path in the app.** Rust writes the path of each source file into the
program, for its error messages, and the packages' sources are in your home folder: the app
would show your account name to whoever downloads it. So `npm run tauri` goes through
`scripts/tauri.mjs`, which for `build` has the compiler write `/build` in place of your home
folder (`--remap-path-prefix`). The path is read when you build and is never in the repository.
Running `npx tauri build` or `cargo build` yourself skips this: don't share such a build.
Compiler flags in `RUSTFLAGS` are kept, but those in a Cargo configuration file
(`.cargo/config.toml`) are ignored in these builds: cargo reads flags from one place only.
Cargo's own setting for it, `trim-paths`, isn't stable yet (Cargo 1.100).

**The app's own licence.** `LICENSE` is copied into the app as `LICENSE.txt`, next to the notices
below: whoever gets a copy of a GPL program must get the licence with it.

**Licence notices.** The app ships `THIRD-PARTY-NOTICES.txt` (inside `ClueDiff.app` at
`Contents/Resources/resources/`), because MIT, ISC and OFL ask for their notice to go
with every copy. The file is generated and committed at
`src-tauri/resources/THIRD-PARTY-NOTICES.txt` (about 480 KB). It holds:

- the icons' licences (`src/ui/icons-LICENSE.txt`: Lucide ISC, Feather MIT, Octicons MIT);
- the Geist fonts' SIL OFL (`src/assets/fonts/OFL.txt`);
- the licence files of the npm packages in the production bundle: a Vite build with
  source maps lists every module it bundled (20 packages; dev tools such as Vitest don't
  ship), plus the MIT notices of Vite, Rolldown and esbuild (Rolldown's runtime), whose helpers the build writes into
  the bundle;
- `scripts/extra-notices.txt`, written by hand: notices that no package carries (the
  SHA-1 collision detection MIT licence behind `sha1-checked`, the Unicode data licence
  behind `@marijn/find-cluster-break`, where to get the MPL 2.0 crates' source). Add an
  entry when a dependency embeds code or data under a licence of its own;
- the Rust crates (about 300), from `cargo about`, configured in `src-tauri/about.toml`
  and `src-tauri/about.hbs`. ClueDiff itself is left out (`publish = false`).

To regenerate it after changing dependencies (needs `npm ci` and
`cargo install cargo-about --locked --version 0.9.3 --features cli`):

```sh
npm run notices
```

`npm run notices:check` fails if the committed file is out of date. CI runs it on Linux
for every pull request, with cargo-about 0.9.3 (the script refuses another version). The
script also fails on an npm package without a licence or a licence file, and `cargo about`
fails (`--fail --locked`) on a Rust licence that `about.toml` doesn't list in `accepted`:
add it only after reading the licence. The file is always checked out with LF line endings
(`.gitattributes`). There is no entry in the app to open the file yet.

**Which git the app uses.** The start screen shows it, with its version, small in the
bottom-right corner. ClueDiff takes
the first git that is 2.45 or newer and that nobody else on the Mac could replace, from
the folders of the `PATH` it was started with, then `/opt/homebrew/bin`,
`/usr/local/bin` and `/opt/local/bin` (Homebrew and MacPorts). Started from Finder or
the Dock, an app gets the system's `PATH` (`/usr/bin:/bin:/usr/sbin:/sbin`), not the one
your shell sets up in `~/.zshrc`: so it uses `/usr/bin/git` (from the Xcode Command Line
Tools) when that is new enough, else a Homebrew git. Started from Terminal it uses the
git your shell uses. **Change git…** picks another one: on the start screen, and under
"Couldn't read the repository" (the repository is then read again). It must pass the same
checks; in the file picker, ⌘⇧G opens a folder such as `/opt/homebrew/bin`. The picker
may hand back the file a link leads to, such as Homebrew's versioned
`/opt/homebrew/Cellar/git/<version>/bin/git` for `/opt/homebrew/bin/git`. Only the git
picked is run; then, for a file in Homebrew's layout (`<prefix>/Cellar/git/…`), the link
`<prefix>/bin/git` is saved instead if it is a place ClueDiff searches and still leads to
that file, so the choice survives `brew upgrade`. A link picked, or any other file, is kept
as it is. **Use automatic** goes back. The choice is saved in `settings.json` in
`~/Library/Application Support/dev.cluediff.desktop` (a folder ClueDiff creates is
private to the user), written through a new file with a random name and then renamed. The
start screen checks git again each time it shows it, so its version is the one installed
now. One search for git takes at most 10 s, each `git --version` at most 3 s of it, so a
git that hangs leaves time for the next one; it ends sooner when the request or git call
it is part of has less time left. On Windows the app still runs the
`git` its `PATH` names: there is no **Change git…**, and a saved choice is ignored.

## Tested build (R0.1)

Built and checked by hand on 2 Dec 2026, on macOS 27.2.1 (Apple Silicon, arm64) with
git 2.54.0, from commit `62030f7` plus this build's changes:

- Comparisons of a branch with a worktree, a worktree with a branch and two branches:
  the expected changed and untracked files, and the expected side-by-side diffs.
- Keyboard only (macOS "Keyboard navigation" on): every control and every file of the
  list is reached with Tab and works with Space, Enter and the arrow keys.
- No writes: the size, modification time and content hash of every file of the test
  repository and its worktree were the same before and after.
- Quitting (after the previews had loaded) deletes the snapshot folders of the kept
  comparisons.

## Update the installed app

```sh
scripts/update-app
```

Run it in the clone that is on `main`: it pulls, builds the app while the installed one
stays open, then closes ClueDiff, moves the old app to the Trash, installs the new one
and reopens ClueDiff if it was open. A failed build or copy leaves the old app in place.
It does nothing when the app hasn't changed: the commit an app was built from is in its
`Contents/Resources/commit.txt`. When a package changed it stops before building:
check the new packages, then run `scripts/update-app --packages-checked`.

## Signed build

The build people download is signed with a Developer ID and notarized by Apple, so a
downloaded copy opens with only macOS's "downloaded from the internet" question, without
**Open Anyway**. It is made by `.github/workflows/release.yml` on GitHub's macOS runner
(Apple Silicon), never on a developer's Mac. Two ways to start it:

- **Push a tag `v<version>`** (see "Release"): it builds, then puts the disk image and its
  SHA-256 file in a **draft** GitHub Release for that tag. The draft is published by hand,
  after the release checks and only once the run (and any rerun) has finished: a run that
  finds its tag's release already published fails without changing it.
- **By hand** (Actions → Release → Run workflow, or `gh workflow run release.yml --ref
  <branch>`): the same build, kept only as the run's artifact (30 days), to try a change.

What it does, in order:

1. Checks that `tauri.conf.json` and `package.json` have the same version and, for a tag,
   that the tag is `v` + that version.
2. Compiles the app (`npm run tauri build -- --no-bundle`, through `scripts/tauri.mjs`)
   **before** any secret is in the job, so the packages' install and build scripts run
   without the certificate or the key. They run on the same machine, though, so they could
   still change files the later steps use: the same trust as any local build from the lock
   files. No caches: a release is built from scratch.
3. Loads the certificate into a keychain of this run, with a random password, and writes
   the notarization key to a private file. Both are deleted at the end, even after a failure.
4. `npm run tauri bundle -- --bundles app,dmg`: Tauri signs the app with the hardened
   runtime, has Apple notarize it and staples the ticket to it, then makes the disk image.
5. Signs the disk image too, has it notarized and staples it, so it opens without a warning
   even offline.
6. Checks what a Mac checks when it opens a downloaded copy, on the app and on the copy
   inside the disk image: the signature (`codesign --verify --strict`), the team, the secure
   timestamp, the hardened runtime, Gatekeeper's answer (`spctl`, "Notarized Developer
   ID") and the stapled ticket. It also fails if the runner's home folder path is in the app.

**Secrets**, in the repository's GitHub Actions secrets, never in the repository:
`APPLE_CERTIFICATE` (the Developer ID Application certificate and its private key, a
`.p12` in base64), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY` (the
certificate's name, "Developer ID Application: <name> (<team ID>)"), `APPLE_TEAM_ID`, and the
App Store Connect API key for notarization: `APPLE_API_ISSUER` (issuer ID), `APPLE_API_KEY`
(key ID) and `APPLE_API_KEY_P8` (the `.p8` file's text). Only this workflow uses them, and
it never runs for pull requests. The job that writes the GitHub Release gets none of them.

**When the certificate expires** (the current one is valid until 18 January 2028): make a new Developer ID Application certificate in the Apple
Developer account, export it with its key as `.p12`, and replace `APPLE_CERTIFICATE`,
`APPLE_CERTIFICATE_PASSWORD` and, if the name changed, `APPLE_SIGNING_IDENTITY`. Apps signed
before the expiry keep opening: the secure timestamp shows they were signed in time.

**Entitlements:** none. The hardened runtime is on (Tauri's default), and ClueDiff needs
no exception from it: it runs git, `gh`, the agents and `sandbox-exec` as separate
programs, loads no other library and sends no Apple Events.

## Release

The full list is the release task in Notion (T290). Two steps are specific to ClueDiff.

**Deploy the website before publishing a release** ([site.md](site.md), "Run, build,
deploy"): a merge doesn't deploy it, and the app's "Learn more" links point at sections of
the guide that must be online.

**Every release pushes the tag `v<version>`** (the `version` in
`src-tauri/tauri.conf.json`, e.g. `v0.1.1`) **before the build is published**. The app's
"Use with Claude Code / Codex" panel installs both plugins from that tag of the
public repository (see `src-tauri/src/plugin.rs`). Both installs require the tag to exist.

1. Bump `version` to the release's in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and
   `package.json`, and in the two lock files (`src-tauri/Cargo.lock`, `package-lock.json`). The
   first published release is `v0.1.1`: `v0.1.0` was tagged and built but never published,
   because Elisa's check of that build found CD-481 (27 Dec 2026). The plugin has
   one version of its own, shared by its two manifests:
   `claude-code-plugin/.claude-plugin/plugin.json` (Claude Code) and
   `claude-code-plugin/plugin.json` (Codex). When anything in `claude-code-plugin/`
   changes, bump it in both to the same number: Claude Code and Codex give users a new
   copy only when that version changes, and the app offers an update only to an older one
   ([opening.md](opening.md), "Updating the plugins"). `npm test` fails while the two differ
   (`scripts/plugin-version.test.ts`). To see whether the plugin changed since the last
   release: `git diff --stat v<last release> -- claude-code-plugin`.
2. Tag the commit the release is built from: `git tag v<version>`, then
   `git push origin v<version>`.
3. The tag starts the signed build ("Signed build"), which also checks that no home folder
   path is in the app. When its run is green, download the disk image from the draft
   release in a browser (so macOS marks it as downloaded), on a Mac other than the one that
   pushed the tag if possible, or in another user account. Drag the app to Applications
   and open it: macOS only asks whether to open an app downloaded from the internet, with
   no **Open Anyway**. `spctl -a -vv /Applications/ClueDiff.app` says
   `source=Notarized Developer ID`.
4. Check both installs from the tag using that app's setup panel. With a clean
   Codex profile, ask Codex to open the task worktree and a changed file's diff.
   Turn on Open with, reopen the ChatGPT app and verify the icon and the selected file's
   diff in two local projects ([checklist](codex-opening.md#open-with)). When the plugin's
   version changed, install both from the previous tag first (the two commands under
   "Open from Claude Code" and "Open from Codex" in [opening.md](opening.md)), and check that
   the new app says so at start, that **Update plugin** brings both to the new version, and
   that a new session uses it.

Never move or delete a pushed tag: users who installed from it must keep getting the
same code.

## Unfinished features

A feature too big for one pull request is merged in parts, behind one switch (T291): **on**
in development (`npm run tauri dev`, `npm run dev:demo`) and in the tests, **off** in a
release build (`npm run tauri build`, `scripts/update-app`) and always in the online demo.
`CLUEDIFF_UNFINISHED=1` or `=0` before a command sets it for that build, e.g.
`CLUEDIFF_UNFINISHED=1 npm run tauri build` to try a feature in a built app. The page and
the Rust side each read it. Set it yourself for the two commands where their defaults
differ: `npm run tauri dev -- --release` (the page has the feature, its calls fail) and
`npm run tauri build -- --debug` (only the Rust side has it).

Off means it can't be opened or called, not only hidden: the page has no screen for it
(`UNFINISHED` in `src/unfinished.ts`, set by `vite.config.ts`), the Rust code isn't compiled
(`#[cfg(unfinished)]`, set by `src-tauri/build.rs`), and its commands are neither registered
nor granted to the window (they go in a capability file of their own,
`src-tauri/capabilities/unfinished.json`, which is left out). What stays
does nothing: the commands' names, in the page's adapter and in the list of permissions
Tauri generates, the feature's styles, a small script file nothing loads (`MarkdownText`) and
the demo's made-up data. CI checks the commands granted
with the switch off, and that a release build has it off by default. A new feature also adds
a check that the release page has none of its texts (as `ci.yml` had for the PR tab until
Dec 2026). A finished feature drops its `UNFINISHED` and `cfg`, and its
permissions move to `capabilities/default.json`.

Behind the switch now: nothing. The PR tab (T320) was, until it was finished.
