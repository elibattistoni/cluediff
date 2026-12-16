# The product page and the online demo (cluediff.com)

A one-page site that explains ClueDiff and offers the download. Its code is in `site/`.
Next to it, the user guide at cluediff.com/guide/ (see "The guide page"), and at
cluediff.com/demo/ the online demo: the app itself, built for a browser with
fake data (see "The online demo", T220).
It is published on GitHub Pages at https://cluediff.com since 5 Dec 2026 (T282), still as a
preview: it says the app isn't released yet and asks search engines not to index it until
R1.0, when the signed build exists (T270). Notion task: T280.

## Run, build, deploy

| Command | What it does |
| --- | --- |
| `npm run site:dev` | The page at http://localhost:1430, reloading on every change. |
| `npm run site:build` | The static page in `site/dist/` (ignored by git). |
| `npm run site:preview` | Serves `site/dist/` at http://localhost:1431, with the build's CSP (the demo at `/demo/`, after `pages:build`). |
| `npm run demo:build` | The online demo in `site/dist/demo/` (run it after `site:build`, which empties `site/dist/`). |
| `npm run pages:build` | Both, then `site/check-pages.mjs` checks what will be published. What the deploy runs. |
| `npx vitest run site` | The site's tests (also part of `npm test`). |
| `npm run site:favicon` | Remakes `site/public/favicon.ico` from the icon's small drawings. |

The page's dev server can run next to the app's (`npm run dev`, `npm run dev:demo` or
`npm run tauri dev`): it keeps its own Vite cache in `node_modules/.vite-site`. With one
shared cache, the server started second rewrote the other's files and the app opened as a
blank page.

**Deploy:** `.github/workflows/site.yml` runs every TypeScript test and builds the page and
the demo (`npm run pages:build`) on every pull request that touches what they are built from
(`site/`, `docs/guide/`, all of `src/`, the app's `index.html`, `vite.demo.config.ts`,
`tsconfig.json`, the icon, the npm files, the workflow). On `main` it also deploys both to GitHub Pages, at
https://cluediff.com (see "Domain"), as one artifact: every deploy holds the page and the
demo. The deploy job alone has the Pages rights.
`ci.yml` (the app's tests) skips changes that touch only `site/`. That is safe while `main`
requires no status checks: a required check that is skipped blocks the merge.

GitHub Pages must be switched on once, with **Settings → Pages → Source: GitHub Actions**.

## The online demo

The app at cluediff.com/demo/, with the demo backend (`src/backend/demo.ts`) instead of
Rust and git, so people can try ClueDiff in a browser before downloading it (T220).

- **Build:** `vite.demo.config.ts` builds the app's `index.html` with `base: "/demo/"` into
  `site/dist/demo/`. It sets `VITE_BACKEND` to `demo` at build time, so `createBackend`
  (`src/backend/index.ts`) returns the demo backend and the bundler leaves the Tauri adapter
  out of the files.
- **Content Security Policy:** a meta tag added at build time: scripts, styles, fonts and
  images only from the site, no requests elsewhere. Unlike the desktop app, styles also allow
  `'unsafe-inline'`: CodeMirror adds `<style>` tags while it runs, and a static page gets no
  per-load nonce to allow them (`src/cspNonce.ts`). Elisa's choice, 8 Dec 2026, over a fixed
  nonce, which would protect no better. Scripts stay `'self'` only.
- **Checks** (`site/check-pages.mjs`, after the build, before the deploy):
  - each page has exactly one policy (HTML comments don't count), as the first element of
    its head, so it is in force before anything loads, with exactly the expected directives (a second copy of them lives in the script on purpose: changing
    a policy means changing both);
  - the product page and the guide may load scripts, but only the site's own files (CD-442,
    see "Stack"): each `<script>` is a module with a `src` under `/assets/` and nothing
    inside, and it and the files it imports are in the output. No `<style>`, no `style="…"`
    or `onclick="…"` in their HTML, nor a `style="…"` in HTML a script adds (found by its
    spelling in the script's text, so not one a script puts together from pieces);
  - every file the demo loads (its page's `src`, `href` and each `srcset` candidate, its
    CSS's `url()`, its scripts' imports and Vite's preload list) is on the site, under
    `/demo/`, and in the output. Imports are read by Vite's own parser
    (`site/page-parts.mjs`), so the fake code the demo shows (`from "./login"`) is not
    taken for one. An `import()` whose file name is put together while the script runs can't
    be checked (there is none today);
  - no demo script, in any folder, holds the Tauri bridge (`__TAURI_INTERNALS__`,
    `ipc.localhost`, `pick_repo`).

  It matches the pages and styles with patterns, not an HTML parser; a build whose output it no
  longer recognises fails. Tested on 8 Dec 2026 against 13 broken copies of the output (an
  extra or doubled directive, `'unsafe-eval'`, the policy after a stylesheet, only in a
  comment, or not first in the head, a script on the page, a file outside `/demo/`, a
  missing chunk, dynamic import or font, a bad `srcset` candidate, the bridge in a nested
  `.mjs`): it failed on each. Two valid copies passed (a `srcset` of two present files, a
  `./x.js` path in plain text). The pages' script checks were tested on 16 Dec 2026 the
  same way: 25 broken copies refused (inline scripts, styles and handlers, however they are
  quoted; a script, a preload or an import from another site; a missing script or import;
  `'unsafe-inline'`, a `connect-src`, no `worker-src`), and 2 valid ones passed. Codex's
  two reviews of PR #119 found the spellings the first versions missed.
- **Only imported files:** `publicDir: false`, so a root `public/` folder (none today),
  which the workflow's path filters don't watch, can't slip into the demo.
- **The story:** a coding agent fixed the login of notes-app, a small made-up app, in its own
  worktree (`/demo/notes-app-agent`): one commit and uncommitted work. The welcome screen
  (`src/DemoIntro.tsx`, demo only) tells it, and its button opens the agent's worktree on
  `src/login.ts`, the fix (`DEMO_START_FILE`). The same fake data still covers every change
  kind, a binary file, a 30,000-line file, the ignored files and a 5,000-commit history,
  which the tests (`src/backend/backend.test.ts`) and `npm run dev:demo` rely on.
- **Ask why examples:** three lines of the story carry a coloured dot (`DEMO_ASK_EXAMPLES` in
  `src/backend/demo.ts`): the fix in `src/login.ts`, the test's fake `fetch` in
  `src/login.test.ts`, and an unexplained `"license": null` in `package.json`. The dot opens
  the Ask why card with a prepared question and answer, labelled "Example", with a note that
  in the app the user's own Claude Code answers (`EXAMPLE_NOTE` in `src/ask.ts`). The card is
  the app's own, so its wording stays the same as the app's (T292).
  - **Where:** an example names its lines by their text, and the lines the other side must
    have (`otherLines`: the file's change its answer describes), so its dot follows that
    change of the file across branches, and doesn't show with a side A that lacks it. An
    answer speaks only of its own file: the same file change can come with other files'
    changes or without them.
  - **The dot** is a `<button>` in Ask why's own layer (`AskWhy.tsx`), drawn over an empty
    gutter that only keeps the room: CodeMirror marks its gutters `aria-hidden`, so a button
    inside one would be hidden from screen readers. Each click moves the focus into the
    card; closing a card a dot opened puts the focus back on the dot.
  - **The answers** are written like the app's: about 80 words, from the diff and the file
    alone. B is the agent's worktree, for which the app sends no commit message, so they
    don't cite one. The first one was checked against `fetch`'s behaviour (for a GET
    request with a body, the promise rejects with a `TypeError` before anything is sent).
    The card names the answer as its description (`aria-describedby`), so a screen reader
    reads it when the card opens on it.
  - "Ask again" asks the demo backend, which answers that no agent runs in the demo. The
    welcome screen points at the dots. Tests check that every example sits on lines the
    agent changed (the diff never folds them away), with its `otherLines` on the other side.
- **Phones:** below 768 px a note covers the app ("Best on a computer"), with **Continue
  anyway**; there is no phone layout (decided 7 Dec 2026). It is a native `<dialog>` opened
  with `showModal()` only while the screen is that narrow, so the app behind it can't take
  the keyboard focus; Esc or the button closes it for the visit and focuses the welcome
  button.
- **Kept up to date:** every merge to `main` that changes the app redeploys the demo (decided
  7 Dec 2026). A feature that needs new fake data to show in the demo adds it to
  `src/backend/demo.ts` in the same pull request; `AGENTS.md` tells agents to say so before
  the PR, and to say before the merge that it redeploys the public demo. Between releases the
  demo can show features the downloadable app doesn't have yet.
- **Not indexed** until R1.0, like the page (see "Before launch").
- **Checked** on 8 Dec 2026 in Chromium and WebKit (Playwright), at 1440 and 375 px: no
  console errors, no policy violations, no request outside the site. Not yet on a real phone.
  The Ask why examples and the page's buttons were checked the same way, in both engines.

## The guide page (cluediff.com/guide/)

The user guide, built from `docs/guide/` (CD-413). The app opens it from Help → ClueDiff
Guide, and its "Learn more" links point at sections (`#claude-code` and so on; the list is
"Links from the app" in `docs/guide/README.md`), CD-414. How the guide is written:
`docs/guide/README.md`.

- **A ClueDiff window** (CD-443, chosen by Elisa on 15 Dec 2026): one section at a time. Side A
  has its steps, side B shows what the chosen step looks like in the app, and the section's full
  text is folded under both. Below 900 px it's one column, with side B inside the step. The
  bar on the left has the sections (in the order of README's table "The sections", under its
  groups), **First ten minutes** (the quick start's steps, each with the section that goes on
  from it) and **Problems** (every `###` heading of `troubleshooting.md`). The product page links
  to the guide from its header (**Guide**) and footer (**User guide**).
- **Without JavaScript** the page is a plain one: every section with its steps and its full text,
  one after the other. `guide.ts` only shows and hides what `render.mjs` wrote, so nothing can be
  read only with a script. The full text is folded with `hidden="until-found"`: the browser's own
  search finds its words and unfolds it, where the browser supports that.

  | File in `site/guide/` | What it does |
  | --- | --- |
  | `index.html` | The frame, with the window's controls hidden until `guide.ts` runs. |
  | `render.mjs` | Markdown to HTML, and the checks that stop the build. |
  | `guide.ts` | The window: addresses, steps, panels, search, what the browser remembers. |
  | `scenes.ts` | What side B shows for each step, found by the step's title. |
  | `drawings.ts`, `drawings.css` | The scenes that aren't in the app's window: the disk image, the start screen, a command, a table. |
  | `guide.css` | The page, plain and as a window. |

- **Scenes:** the working copy of the app (below) in a given state, one of the places ClueDiff is
  opened from (`site/kit/agents.ts`), or a drawing. Commands, tables, shortcuts and problems are
  copied from the page itself, so they can't differ from the guide. A step without a scene, or a
  scene without its step, stops the build (`sceneProblems`). The panel and the disk image are
  drawings: they install nothing, and say so.
- **Search** looks through all the text, also the folded one. Every word must be in the section;
  `/` goes to the field, Enter opens the first section found.
- **What the browser remembers:** the chosen agent, the sections read to their last step and the
  problems marked as solved, in `localStorage` under `cluediff-guide`. It stays on the reader's
  computer, nothing is sent; with storage off, the guide works the same and forgets.
- **Up and Down** change step only while a step has the focus: anywhere else they scroll.
- **Built, not written:** `site/guide/index.html` is the frame. Its markers
  `<!-- guide:contents -->` and `<!-- guide:sections -->` are filled when the site is
  built, and on every load in `npm run site:dev`, by a plugin in `site/vite.config.ts`
  that calls `site/guide/render.mjs`. The dev server reloads the page when a guide file
  changes.
- **Markdown to HTML:** the `marked` package (a dev dependency, pinned; no dependencies of
  its own; checked on 14 Dec 2026: since 2011, about 150 million downloads a week, MIT,
  no install scripts; 18.4.0 rather than the 6-day-old 18.4.1). GitHub-flavoured
  Markdown, so tables work.
- **Addresses:** each opens its section. A part's also unfolds the full text, and a problem's shows
  that problem on side B. A section's is its anchor; a part's is the section's anchor, a dash, and
  GitHub's address for the heading (`slug()` in `render.mjs`, the rules of
  github-slugger: `-1` for a second equal heading, and an address a heading already
  took is skipped). Headings inside a list or a quote get one too. Links between files
  (`codex.md#ask-codex`, `#ask-codex` within a file, `codex.md`) become links within the
  page; a link to a file's title goes to its section. Old anchors (README's table)
  become empty `<span id>`s at the start of the section that holds them now.
- **The build stops** (`render.mjs` throws, with every problem it found) on: a file
  missing from README's table or a row without its file, a row of that table with a cell
  missing (alone: it stops before the other checks), a step not written as README's "Steps"
  says, a section without a group or
  apart from the others of its group, a title unlike the table's,
  a file not starting with one `#` heading, a link in a title (the list of sections
  links to it), a heading deeper than `#####`, two equal addresses, a link to a missing
  file or part, a link that is neither a valid `https://` address nor within the guide,
  raw HTML (also in a picture's alt text), a picture that isn't a plain `.png` file in
  `docs/guide/images/` (an SVG published on the site could run code when opened at its
  own address; a symbolic link could publish a file from elsewhere), or one without alt
  text. Attributes are escaped as marked escapes them: an entity already written
  (`&amp;`, `&#38;`) stays for the browser to read. Codex
  review of PR #104 found the gaps in the first version.
- **Pictures** (CD-422): `![alt](images/x.png)` becomes an `<img>` with the
  path from `site/guide/`, so Vite copies the file into the build with a hashed name.
  The plugin runs before Vite's own HTML step for that. In dev the picture is served
  from `/@fs/`, since Vite rewrites only the build's relative paths. The pictures are
  taken at 2×, so the build reads each PNG's size and writes half of it as `width` and
  `height`: they show at the app's real size, and the text doesn't move when one loads.
- **Wide tables and code blocks** scroll sideways in their own box, not the page. The box
  takes the keyboard focus (`tabindex="0"`), and a table's box is a region named after
  its section, for screen readers.
- **Checks:** `site/guide/render.test.ts` (addresses as on GitHub, links, each problem
  that stops the build, the real `docs/guide/`); `site/guide/scenes.test.ts` (what the scenes take
  from the guide is there, and the numbers they repeat are the guide's); `check-pages.mjs` gives the page the
  product page's checks (the same CSP, only the site's own scripts) and checks that every address the
  guide makes, and every section `src/guide.ts` links to, is on the built page once,
  and that every `#` link on it leads somewhere. `site/tokens.test.ts` checks the
  tokens `guide.css` uses.
- **Checked** on 16 Dec 2026 in Chromium and WebKit (Playwright), on a build with the real policy,
  at 375, 1440 and 1680 px with reduced motion: all 79 scenes, the 138 addresses the guide had
  before the window, the three panels, search, the keyboard alone, and the page without
  JavaScript. No console errors, no request outside the site, no sideways scroll. Playwright's
  screenshots make WebKit log a refused stylesheet (its own injected style, on the product page
  too); without a screenshot, nothing is logged. Not on a real phone, nor with a screen reader.
- **The address and the section anchors never change:** installed apps link to them.

## Domain

cluediff.com is registered at Namecheap and points to GitHub Pages since 5 Dec 2026 (T282):

- **Verified** for GitHub Pages in Elisa's account settings (github.com/settings/pages),
  with a `_github-pages-challenge-elibattistoni` TXT record. Only this account can then
  use the domain on GitHub Pages, so nobody else can take it over. Keep that record.
- **DNS at Namecheap** (Advanced DNS → Host Records): four `A` records for `@` with GitHub
  Pages' addresses `185.199.108.153` to `185.199.111.153`, and a `CNAME` for `www` to
  `elibattistoni.github.io.`. Namecheap's parking records were removed.
- **Repo settings → Pages:** custom domain `cluediff.com`, **Enforce HTTPS** on (GitHub's
  certificate covers cluediff.com and www.cluediff.com and renews itself). No `CNAME` file
  in the repo: a site deployed by GitHub Actions takes the domain from the settings.
- `www.cluediff.com` and the old https://elibattistoni.github.io/cluediff/ redirect to
  https://cluediff.com.
- **No email** on the domain: Mail Settings on "No Email Service" (Namecheap's email
  forwarding was on, unused). Two TXT records stop others sending mail in its name:
  `v=spf1 -all` on `@` (no server may send as cluediff.com) and
  `v=DMARC1; p=reject; sp=reject; adkim=s; aspf=s` on `_dmarc` (receivers reject what
  fails). Remove both if the domain ever gets email.

## Stack

- **Plain HTML and CSS.** One `site/index.html`, one `site/site.css` (plus the guide page,
  see "The guide page").
- **JavaScript is allowed since 16 Dec 2026 (CD-442), only from the site's own files**, for
  the working copy of the app (see below). The text of a page stays in its HTML, readable
  without JavaScript. The policy has no `connect-src`, so a script can't use `fetch`, a
  socket or a beacon; it can still load the site's own files and follow a link.
  `worker-src 'none'`: workers would otherwise follow `script-src`. `style-src 'self'` stays: a `style="…"` is refused, also in HTML a script
  adds; setting one from a script (`element.style.top = …`) works.
- **Vite** builds it, because the repo already has it (no new packages). It lets the page
  use the app's files from one source: `src/styles/fonts.css` with the bundled Geist and
  Geist Mono, and `src-tauri/icons/app-icon-32.svg` for the logo. The build gives these
  files hashed names. Config: `site/vite.config.ts`, run with `vite site`.
- **Relative URLs** (`base: "./"`), so the same build works at the root of cluediff.com
  and under any sub-path (e.g. `site:preview`, or `/cluediff/` before the domain).
- **No third-party requests.** Fonts and icon are served by the site itself, so there are
  no cookies and no cookie banner. The build adds a Content Security Policy meta tag that
  allows only the site's own scripts, styles, fonts and images. It is added only to
  the build, because the dev server injects its own script. Vite's inlining of small files
  as `data:` URLs is off (`assetsInlineLimit: 0`), as the CSP needs.
- **An `<img>` can't reach outside `site/` in dev.** Vite rewrites a `url()` in CSS to a
  file outside `site/` in both dev and build, but an `<img src="../…">` only in the build.
  So the logo is a CSS background.

## The working copy of the app (site/kit/)

A small copy of ClueDiff's window that works in the page: files, History, pull requests and
Ask why, on a made-up project. The product page and the guide share it (CD-442). It imitates
the app and runs none of its code: the app itself, with CodeMirror, is the demo's job.

| File | What it holds |
| --- | --- |
| `window.ts` | `mountWindow(element, options)`: the window, and methods to show a state (`show`, `select`, `card`, `ask`, `agentSaves`, `point`). |
| `agents.ts` | `mountAgent(element, place, options)`: where ClueDiff is opened from: Claude Code in a terminal and in the Claude desktop app, Codex in the ChatGPT app, the `cluediff` command. |
| `project.ts` | The made-up project, and `STORY` and `PULL_STORY`: the files and lines a page points at. |
| `text.ts`, `icons.ts` | Escaping and code colours; the icons. |
| `kit.css` | Every rule under `.kit`. The page loads `tokens.css` and the fonts, and sets `--kit-height` and `--kit-panel`. |
| `index.html`, `try.ts`, `try.css` | A page to try every state: http://localhost:1430/kit/ with `npm run site:dev`. Never published. |

- **The story** (Elisa, 16 Dec 2026): notes-app, as in the demo, with another change: the
  agent made a failed sync try again. Ask why warns that a note could be saved twice.
- **The code is written as diffs** in `project.ts`; line numbers, counts and folds are
  worked out from them, as the app folds (3 lines kept, 6 or more folded). `¦` marks changed
  words. The sample `retry` really works: a test runs it.
- **Answers** use only what the app sends: the file and its diff, plus B's commit message for
  a commit, or the pull request's title and description. They say so when the diff doesn't
  give the reason. Lines without a prepared answer, or another question, get a note that no
  agent reads them here.
- **It says it's an example** (Codex's review, 16 Dec 2026): every step of the card has
  "An example: nothing is sent from this page.", as the rest copies the app's wording.
- **Ask why in a pull request** is in the app since 16 Dec 2026 (T320). Until R1.0 is out, a
  page that shows it says "Coming next".
- **Like the app:** the icons, the folds, the card's wording and the models. `kit.test.ts`
  compares the icons with `src/ui/icons.tsx` and the agents with `src/ask.ts`; the rest is
  by hand, so a change to the app's look may need one here.
- **No fake buttons:** what does nothing here (Changed / All, the side menus, Open in GitHub)
  is drawn, not a button.
- **Narrow windows** (below 760 px, the window's own width): the panel goes above the diff.
  A finger selects lines from their numbers; on the code it scrolls.
- **Long lines:** at every width, each side is at least as wide as its longest line (the
  `--longest-…` properties). Where both don't fit, the diff scrolls sideways and starts at
  side B. **Wrap lines** (wide windows) wraps them instead.
- **Keyboard and screen readers:** as in the app, one Tab stop in the list, then the arrows;
  Enter asks; Esc closes. The blue dots are buttons, so an example needs no mouse. In the
  card, the focus goes to each step's main control. One hidden status line, always in the
  page, says what changed: a new one wouldn't be read out. A page's own calls never take
  the focus.
- **Type check:** `site/kit` is in the root `tsconfig.json`, and `site.yml` runs `tsc`.
- **Checked** on 16 Dec 2026 in Chromium and WebKit (Playwright), built with the real policy,
  at 375, 1440 and 1680 px (the last with reduced motion): no console errors, no policy
  violations, no request after loading, no sideways scroll, every line readable to its end
  (also at 320, 768 and 1024 px). A finger's drag only in Chromium's phone mode. Not on a
  real phone, nor with a screen reader.

## Icons

The page uses the app icon's drawings for small sizes (T131), not the full icon: scaled
down to 16–32 px the full icon's lines blur. See `docs/design.md`, "App icon".

- **Browser-tab icon:** `site/public/favicon.ico` holds a 16 px image from
  `src-tauri/icons/app-icon-16.svg` and a 32 px image from `app-icon-32.svg`. The browser
  picks the one that fits the screen (a 16 px tab has 32 pixels on a Retina screen). No SVG
  favicon: a browser would use that one drawing at every screen density. Vite copies
  `site/public/` to the site's root unchanged, so the file keeps its name and also answers
  the `/favicon.ico` that browsers ask for on their own (at cluediff.com).
- **After changing either drawing**, run `npm run site:favicon` and commit the new `.ico`.
  The script renders each SVG with the Tauri CLI (already in the repo) and packs the two
  PNGs into one file. `site/favicon.test.ts` checks that the file holds a 16 px and a 32 px
  PNG; it can't tell whether the images are up to date with the SVGs.
- **Icon licences:** the drawn app window uses the app's icons, from Lucide (some derived
  from Feather). Their licences ask that the notice go with every copy, so the site ships
  `site/public/icons-LICENSE.txt` (served as `/icons-LICENSE.txt`), a copy of
  `src/ui/icons-LICENSE.txt`. `site/icons-license.test.ts` fails if the two differ: after
  updating Lucide in the app, copy the file again.
- **Header logo:** `app-icon-32.svg` at exactly 32 px, so its lines sit on whole pixels on
  1× and 2× screens (Elisa's choice, 5 Dec 2026, from a side-by-side comparison with the
  full icon at 28 px, which smudged on 1× screens, and the 32 px drawing shrunk to 28 px).

## Colours

The site is dark only. `src/styles/tokens.css` switches to dark only when the system is
dark, so the site can't import it as it is. `site/tokens.css` holds the dark values the
page uses. `site/tokens.test.ts` fails if any of them differs from the app's dark value. It
also checks that every token the site's CSS files use is defined, and that the page's text
colours reach 4.5 : 1 on the backgrounds they sit on, buttons and badges included. The drawn
app window is left out: it is one image for screen readers. Values
only the site uses start with `--site-`:

| Token | Value | Use |
| --- | --- | --- |
| `--site-text-soft` | `#C9CEDA` | Body text under a heading in a diff row |
| `--site-accent-hover` | `#A9C1FF` | A hovered link |
| `--site-selection` | `#1F3459` | Selected lines, in the Ask why drawing (step 1) and the working copy of the app |

`--shadow-float` is the app's own token (its dark value), for the drawn Ask why card.

## Design: direction A, "The page is a diff"

Chosen by Elisa on 5 Dec 2026 from three directions (T280). The whole page is a
side-by-side diff, like the app's comparison screen. Side A "without ClueDiff" (orange
badge) is on the left, side B "with ClueDiff" (sky blue badge) on the right, and a 1 px line
runs between them down the page. Top to bottom:

1. **Navigation:** icon and name, GitHub, Licence (to the footer), Try the demo (to
   `/demo/`).
2. **Diff headers:** badge A and badge B, like the app's.
3. **Hero, a changed line.** Removed: "Agents write the code. You trust it." Added, the
   page's only `h1`: "…You read it." Only "trust" and "read" carry the stronger word tint.
   Under B: the lead paragraph, "Try the demo" (the main button) and the download button
   (secondary). Under A: filler, as in a real diff. The title is at most 56 px, so both
   sides wrap to the same number of lines and the lead starts where A's title ends (at 60 px,
   "trust" took a third line at 1440 px; Elisa, 14 Dec 2026). The lead is 18 px.
4. **Section bars** look like the app's "unchanged lines" bar: `@@ what changes @@`.
5. **What changes:** three rows (lines 12–14), each a removed line on the left and an added
   line on the right.
6. **The comparison screen:** the app window, full width (drawn, see "The drawn app
   window").
7. **Ask why** (CD-402, 14 Dec 2026): its own section, because it is what sets ClueDiff
   apart. Line 15: "The agent's reasons are gone" on A; on B a short paragraph and the
   drawn card (see "The Ask why drawing"). The paragraph says what is sent and to whom,
   never less than the app's card (guide section `what-ask-why-sends`), and "In preview in
   1.0." in words: no "Preview" chip next to the heading (Elisa, 14 Dec 2026; the drawn
   card keeps the app's own tag). Order (Elisa, 14 Dec 2026): comparison screen → with
   your agent (CD-393) → ask why → works with (CD-394) → facts. Until CD-393 exists, Ask
   why follows the comparison screen. Copy for agent shows here only: CD-393 doesn't show
   it again.
8. **The facts:** five added lines on the right side only, each with a key in monospace:
   offline (with the Ask why exception: the question, the selected lines, the file's path
   and diff, the file itself or, for a large one, the part around them, and any commit
   message, or a whole pull request's title and description, go through the user's own
   Claude Code to Anthropic or Codex to OpenAI, T292; Codex review of PR #65; and with
   Pull requests, which asks GitHub through the user's own GitHub CLI, T320), source, requires, price ("The diff viewer is free, forever.", T255, then the demand test
   for Pro: "Pro is coming: watch releases on GitHub.", linking to the repo's releases).
   Left: filler. Every row of the page keeps the two sides
   (Elisa's choice, 5 Dec 2026: the full-width block of the artboard broke the diff).
   Line 25 explains opening from Codex CLI with `!cluediff .`, links to the README's
   setup, and attributes the missing prompt button to Codex's current plugin API
   (CD-396; evidence and verification limits in `docs/codex-opening.md`). It also
   mentions desktop project actions as an alternative.
9. **Download:** "Merge and hope." on the left; "Read, then merge." and the same two buttons
   on the right.
10. **Last line**, unchanged on both sides: `// cluediff: gimme a clue about this diff`
   (Elisa's line).
11. **Footer:** copyright, licence, source link.

Line numbers jump between sections (1–3, 12–14, 15, 21–25, 40–41), like the hunks of a real
diff.

No "coming next" section (Elisa, 14 Dec 2026): it had to change with every feature that
shipped. It listed Pull requests ("Free.", T292) and the Pro line, which moved into the
price fact.

**Wording rules** (from the copy review): Ask why says "ask your own Claude Code why they
changed", never "the agent that changed it", because it asks a fresh agent. Use "Coming
next", never a version number. Pricing (T255): "free, forever" promises the diff viewer,
not everything in 1.0. Until R2.0 the page shows no price for Pro; at most it says Pro is a
one-time purchase, never a subscription. No email form for Pro: the GitHub releases link
needs no third-party request and no privacy note.

### The drawn app window

The comparison screen is drawn in HTML and CSS, not a screenshot (Elisa's choice, 6 Dec
2026, T281): it stays sharp at every width, uses the tested tokens, and a screenshot would
go stale with every change to the app's screen. Updated on 14 Dec 2026 (T283) to the app
as it was then, copying its sizes from `src/ui/ui.css` and `src/App.css`:

- **Tab row:** one tab per open repository (checkout-service shown, with the accent
  underline and its close button; notes-app), then the **+** button. The window's three
  dots sit at the row's start: the app's macOS title bar isn't drawn.
- **Toolbar:** the A and B pickers (branch icon; B a worktree, shown as `branch · folder`),
  Wrap lines (on) and Refresh.
- **Icon column** at the left edge, 40 px: Files (selected), History, and Pull requests.
- **Files panel**, 272 px like the app's default: "Files" with the count, then
  **Changed | All** (Changed on) and the **Ignored** toggle (off) on a second row, then the
  folder tree: 32 px rows, a 12 px chevron and the file count on a folder, files indented
  16 px per level, each file with its added and removed lines at the end of its row (both numbers, a zero included, as in the app).
- **Kind badges:** the app's symbols (T137), inline SVG with its 3-unit stroke:
  • modified, + added, − deleted.

- **Taller** (CD-402, 14 Dec 2026): Elisa found the window too small on a laptop, and it
  already fills the page's width. So the file shows more lines: 25 rows a side (imports,
  the new `retry` import on B, the changed `charge` function and a `refund` function), and
  the tree lists nine files in three folders and one at the top level. About 680 px tall at
  1440 px, near a laptop screen's shape.

At 1440 px the longest code line (B line 15) has 3 px to spare in Chrome and Safari's
engine: a longer line, or a wider panel, gets cut. Lines added for the taller window are
all shorter. When the app's screen changes, update the drawing in the same way, and the
Ask why drawing with it (same file, same lines).

### The Ask why drawing

The Ask why card, drawn in HTML and CSS like the window (CD-402), from the app's
`src/AskCard.tsx`, `src/ask.ts` and `src/App.css`: its texts are the app's own ("Sends
your question, these lines, the file, its path and its diff to Claude Code (Sonnet), on your
account, only when you ask.", the "likely reason, not a fact" note, "Copy for agent",
"Copied: paste it into your agent."). B is a worktree, so the note names no commit message. Lines 13–19 of
`retry.ts`, the same as the window's B side; the asked lines carry the app's accent line.
The answer is made up: the caption says so, and the card has no "Example" tag, because the
app shows that tag only with the demo's own note (Elisa, 14 Dec 2026).

- **Four steps the visitor moves through**, not a loop (Elisa, 14 Dec 2026: a loop that
  plays on its own was too much). 1 the lines selected and the Ask why button, 2 the
  question and what it sends, 3 the answer, 4 "Copied: paste it into your agent." The page
  opens on step 1. The four step chips under the drawing pick a step; **Next** moves one
  on, and reads **Start again** on step 4, back to step 1.
- **CSS only** (the page runs no script): each chip is a `<label>` around a hidden radio
  (`name="ask-step"`), and `.ask:has(#ask-step-N:checked)` rules show step N. Next is one
  `<label for>` per step, pointing at the next radio; only the one for the step shown is
  displayed. Steps share one place (`visibility`, not `display`), so the drawing keeps the
  height of the tallest and nothing below it jumps. A 0.2 s fade between steps, only with
  motion allowed.
- **Keyboard and screen readers:** the radios are a `fieldset` with a hidden legend: Tab
  reaches the shown step, the arrow keys move between steps, and the focused chip shows
  the focus ring. The Next labels are hidden from screen readers (the radios do the same
  job). The drawing is one image (`role="img"`) describing the four steps (what Copy for agent copies: where the lines are,
  the question and the answer, as `src/agentPrompt.ts`); the caption is text.
- **Without `:has()`** (Safari before 15.4, Chrome before 105, Firefox before 121) the
  drawing stays on step 1, and the chips and Next are hidden (`@supports selector(:has(*))`),
  so there are no controls that do nothing. Safari 15.4–15.6 has `:has()` but not `cqi`: there
  the code can be cut on a phone (accepted: old iOS 15 devices, Codex review of PR #100).
- **Narrow screens:** the code's size follows the drawing's width (`min(12.5px, 2.8cqi)`,
  a container query unit), so line 15 is never cut; the card's text keeps its size and
  wraps. Below 400 px of drawing, the file path in its header is hidden.
- **Checked** on 14 Dec 2026 in Chromium and WebKit, at 1440 and 375 px: Next walks
  1 → 2 → 3 → 4 → 1, a chip picks its step, the arrow keys move between steps, and each
  step shows only its own frame.

### Narrow screens

- **Below 1024 px the sides stack**, A above B, row by row, so each removed line sits
  directly above its added line. The last line shows once. A's filler disappears, and so
  does the empty left side of "The facts".
- **Below 600 px (phones)**, the line-number gutter, the side margins and the large titles
  get smaller, and each fact's key goes above its value.
- **The app window** is drawn 1174 px wide (the page's width minus its border). Below that
  width its code lines would get cut, so it keeps that width and is scaled down whole
  (`zoom` steps from 0.88 to 0.24), like an image.
- **Checked** in Chrome at 320, 360, 375, 414, 600, 768, 964, 1023, 1024, 1100, 1240 and 1440 px:
  the page never scrolls sideways, and neither does the window. The window again on
  14 Dec 2026 (T283), in Chromium and WebKit, at 320, 359, 360, 375, 599, 600, 767, 768,
  963, 964, 1099, 1100, 1239, 1240 and 1440 px: it fits its frame, and no code line or
  file row is cut. Again on 14 Dec 2026 (CD-402), the taller window and the Ask why
  drawing, at the same widths, in Chromium and WebKit, with reduced motion on and off: no
  sideways scroll, nothing cut. Not yet checked on a real phone.

### Accessibility

- Line numbers and `−`/`+` markers are hidden from screen readers. Each side A text starts
  with a visually hidden "Without ClueDiff:", so its meaning doesn't depend on colour or
  position.
- The drawn app window is one image (`role="img"`) with a description.
- Until the signed build exists, the download button is a link without a target, marked
  `role="link"` and `aria-disabled` (an `<a>` without `href` has no role of its own).

## Download button

"Try the demo" is the main button wherever a download button is, and the download button is
the secondary one (decided 7 Dec 2026, T220): until the signed build exists, the demo is
what a visitor can use, and the download button shows that an app is coming.

No signed build exists until T270. Until then, both download buttons have the same look but
are not links. The line under them says "Not released yet: the signed build comes with
1.0", with a link to the source on GitHub (Elisa's choice, 5 Dec 2026). At launch, each
button gets an `href` to the signed build, without `role` and `aria-disabled`. The line under it
becomes `ClueDiff 1.0 · macOS, Apple Silicon · <size>`.

## Before launch (R1.0)

- **Remove** `<meta name="robots" content="noindex, nofollow">` from `site/index.html`, and
  the same tag from the demo's (`vite.demo.config.ts`). The domain is already set up (see
  "Domain").
- **Download target and size line**, see "Download button".
- **Facts to verify:**
  - "Works offline, except Ask why and Pull requests. Your code stays on your Mac, unless
    you use Ask why…": check that the R1.0 app makes no other network request, an update
    check included (Ask why's goes through the user's own Claude Code or Codex, Pull
    requests' through the user's own GitHub CLI and git).
  - The build's size (2.1 MB was measured on the R0.1 build).
  - The lowest macOS version, and whether it belongs in "requires".
  - git 2.45 or newer (`MIN_GIT_VERSION` in `src-tauri/src/git/runner.rs`).
- **App window:** check that the drawing still matches the app (see "The drawn app window"),
  or replace it with the online demo.
- **Features shipped after this page was written:** the drawn window shows them since T283
  (repository tabs, the History icon, Changed | All, line counts); the page's text doesn't
  yet (refresh while agents work, tabs, Open in ClueDiff: CD-393).
- **Not designed yet:** a link-preview image (`og:image`), any motion.
