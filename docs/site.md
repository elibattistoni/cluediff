# The product page and the online demo (cluediff.com)

A one-page site that explains ClueDiff and offers the download. Its code is in `site/`.
Next to it, the user guide at cluediff.com/guide/ (see "The guide page"), and at
cluediff.com/demo/ the online demo: the app itself, built for a browser with
fake data (see "The online demo", T220).
It is published on GitHub Pages at https://cluediff.com since 5 Dec 2026 (T282). It offers
the signed app for download and lets search engines list it since the first release, v0.1.1
(27 Dec 2026). Notion task: T280.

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
| `npm run site:og` | Remakes `site/public/og.png`, the link-preview image (see "Link preview"). |

The page's dev server can run next to the app's (`npm run dev`, `npm run dev:demo` or
`npm run tauri dev`): it keeps its own Vite cache in `node_modules/.vite-site`. With one
shared cache, the server started second rewrote the other's files and the app opened as a
blank page.

**Deploy:** `.github/workflows/site.yml` runs every TypeScript test and builds the page and
the demo (`npm run pages:build`) on every pull request that touches what they are built from
(`site/`, `docs/guide/`, all of `src/`, the app's `index.html`, `vite.demo.config.ts`,
`tsconfig.json`, the icon, the npm files, the workflow).

**A merge deploys nothing** (decided 21 Dec 2026, CD-468: coding agents may merge without
asking, so publishing is its own step). To publish what is on `main`, run the workflow by hand:
on GitHub, **Actions → Site → Run workflow** on `main`, or
`gh workflow run site.yml --ref main`. It tests, builds and deploys both to GitHub Pages, at
https://cluediff.com (see "Domain"), as one artifact: every deploy holds the page and the
demo. A run on another branch builds but doesn't deploy. The deploy job alone has the Pages
rights. Since nothing runs on a merge, two pull requests that only clash once both are on
`main` show it at the next deploy, which stops before publishing.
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
- **Kept up to date:** each deploy of the site rebuilds the demo from `main` (by hand since
  21 Dec 2026, see "Run, build, deploy"; before, every merge redeployed it). A feature
  that needs new fake data to show in the demo adds it to
  `src/backend/demo.ts` in the same pull request; `AGENTS.md` tells agents to say so before
  the PR, and to ask after the merge whether to deploy. Between releases the
  demo can show features the downloadable app doesn't have yet.
- **Checked** on 8 Dec 2026 in Chromium and WebKit (Playwright), at 1440 and 375 px: no
  console errors, no policy violations, no request outside the site. Not yet on a real phone.
  The Ask why examples and the page's buttons were checked the same way, in both engines.

## The privacy page (cluediff.com/privacy/)

`site/privacy/`: one column of text, no script, linked from the footers of the product page
and the guide (CD-430). Elisa approved its wording on 25 Dec 2026: a change to it needs her
OK again. It says what the app and the site send, so **a new network request** (an update
check, say) or anything that stores or counts visitors changes this page in the same pull
request, with its "Last updated" date.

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
  to the guide from its tabs (**Guide**) and footer (**User guide**).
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
- **Side B is at least 300 px wide** next to side A, however far the line between them is dragged:
  narrower, the app copy's bar doesn't fit (`LEAST_B` in `guide.ts`, and `guide.css`).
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
  at 375, 900, 1024, 1280, 1440 and 1680 px: all 79 scenes with both agents. At 375 and 1440 px:
  every address the guide had before the window, the three panels, search, the keyboard, and the
  page without JavaScript. No console errors, no request outside the site, no sideways scroll. Playwright's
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

- **HTML, CSS and a script for each page.** The product page is `site/index.html`,
  `site/page.css` and `site/page.ts`; the guide's files are in `site/guide/` (see "The guide
  page"). Both use the working copy of the app (`site/kit/`) and `site/tokens.css`.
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
- **Ask why in a pull request** is in the app since 16 Dec 2026 (T320). The product page
  (see "Wording") and the guide (CD-445) show it as there.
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
- **Icon licences:** the page and the working copy of the app use the app's icons, from Lucide (some derived
  from Feather). Their licences ask that the notice go with every copy, so the site ships
  `site/public/icons-LICENSE.txt` (served as `/icons-LICENSE.txt`), a copy of
  `src/ui/icons-LICENSE.txt`. `site/icons-license.test.ts` fails if the two differ: after
  updating Lucide in the app, copy the file again.
- **Fonts and packages:** the site ships the Geist fonts and the demo's npm packages, whose
  licences ask for their notice too. The build publishes the app's `THIRD-PARTY-NOTICES.txt`
  ([build.md](build.md), "Licence notices") as `/third-party-notices.txt`, linked in the page's footer;
  `site/check-pages.mjs` fails if it's missing.
- **The page's own icons** are `<symbol>`s at the top of `site/index.html`, so they show
  without JavaScript; `site/page.test.ts` compares them with `site/kit/icons.ts`.
- **Header logo:** `app-icon-32.svg` at exactly 32 px, so its lines sit on whole pixels on
  1× and 2× screens (Elisa's choice, 5 Dec 2026, from a side-by-side comparison with the
  full icon at 28 px, which smudged on 1× screens, and the 32 px drawing shrunk to 28 px).

## Link preview

The picture a chat or social site shows for a link to cluediff.com (CD-484): the product
page's `og:image`, 1200 × 630 px, in `site/public/og.png`. Only the product page names one,
not the guide or the privacy page.

- **Source:** `site/og/image.html`, with the site's colours, the app's fonts and the full app
  icon, and one change from the made-up project of `site/kit/`. It isn't published.
- **After changing it**, run `npm run site:og` and commit the new `og.png`. An installed
  Google Chrome draws it, headless with a temporary profile. The script looks for it in
  `/Applications`; `CHROME=<path>` names another place or a Chromium.
  `site/page.test.ts` checks the tags and the picture's size; it can't tell whether the
  picture is up to date with its source.
- **The address is absolute** (`https://cluediff.com/og.png`): the sites that show it don't
  resolve a relative one. The file keeps its name, so a site that already saved the old
  picture may show it for a while after a change.

## Colours

The site is dark only. `src/styles/tokens.css` switches to dark only when the system is
dark, so the site can't import it as it is. `site/tokens.css` holds the dark values the
page uses. `site/tokens.test.ts` fails if any of them differs from the app's dark value. It
also checks that every token the site's CSS files use is defined, and that the pages' text
colours reach 4.5 : 1 on the backgrounds they sit on, buttons and badges included. Values
only the site uses start with `--site-`:

| Token | Value | Use |
| --- | --- | --- |
| `--site-text-soft` | `#C9CEDA` | Body text under a heading in a diff row |
| `--site-accent-hover` | `#A9C1FF` | A hovered link |
| `--site-selection` | `#1F3459` | Selected lines in the working copy of the app |

`--shadow-float` is the app's own token (its dark value), for the Ask why card.

## Design: a wide diff (CD-442)

Chosen by Elisa on 15 Dec 2026 from the designs of CD-438 (version 1). It keeps the idea of
the first page (5 Dec 2026, T280): the page is a diff, side A "without ClueDiff" on the left,
side B "with ClueDiff" on the right. New: it fills the window's width, its bars and icons
are the app's, the line between A and B can be dragged, and the app is a copy that works, not
a drawing. Top to bottom:

1. **Tabs and the A and B bar**, which stay in view; **the rail** of icons at the left edge
   leads to the sections.
2. **Hero, a changed line.** "Agents write the code. You trust it." became "You read it."
3. **The app:** the working copy, with five buttons that show something in it, and a quiet
   link to the full demo.
4. **Ask why:** the four steps, on files or on a pull request, and the list of what is sent.
5. **With your agent:** where ClueDiff is opened from (A) and what opens (B). Under each
   tab's text, the real pictures of that button (CD-442): the guide's own files in
   `docs/guide/images/` (CD-432), not copies; Vite makes them files of the build. Each has
   the guide's alt text and its pixel size (`site/page.test.ts` compares both), and shows
   and hides with its tab. They are at about twice the size they show (`.pic-wide`, `.pic-tall`,
   `.pic-mid` in `page.css`). To change one, change it in the guide: never use the
   uncropped originals, which show account details.
6. **More reasons:** uncommitted work, refreshing on its own, read-only, nothing to sign up
   for (the "offline" text).
7. **Works with:** by agent, then by system. Outside the A and B sides, centred, ticks and no
   green (Elisa).
8. **Get it**, the last line (Elisa's) and the footer with the licence.

How it works:

- **All text is in the HTML**, tables included. `page.ts` only moves things and steers the
  windows. `.needs-script` marks what does nothing without JavaScript: CSS hides it there
  (`scripting: none`), and shows all four ways to open ClueDiff, of which one
  shows at a time otherwise. The step buttons are `disabled` until `page.ts` runs.
- **The line between A and B** is a `separator` that takes the keyboard focus: the arrows move
  it, Home and End go to 18% and 50%, Enter or a double click back to 34%. `--cut` holds the
  share. Its handle runs down the whole page, so the full-width parts lie above it
  (`z-index`): otherwise it would take the clicks in the app's window.
- **The windows' heights are reserved** in CSS, so nothing moves when the script draws them.
- **Step 4 really copies**, as the card then says "Copied". The steps go on from the
  visitor's own lines, question or answer; the example's are used only when there are none.
- **Below 760 px** A goes above B, and the rail, the A and B bar and the line disappear.
  The tables keep every column: the small print sits under each name, not in a column.

**Facts, and where they come from** (change them together):

| On the page | Source |
| --- | --- |
| The table by agent | `docs/guide/works-with.md`: `site/page.test.ts` compares every row |
| The table by system | [platforms.md](platforms.md) |
| What Ask why sends | `docs/guide/what-ask-why-sends.md`, `sentNote` in `src/ask.ts` |
| The numbers of the made-up project | `site/kit/project.ts`: tested too |

**Wording:**

- **Free and open source**, with no hint at a paid version or a price (Elisa, 15 Dec 2026;
  tested).
- **"Offline" never says less than what goes online:** Ask why, GitHub for pull
  requests, installing the plugins, and the guide in the browser.
- **Ask why is a preview**, said in words (Elisa, 14 Dec 2026). It asks "your own Claude Code
  or Codex", never "the agent that changed it": a fresh agent answers.
- **Linux is "planned", never "available".** Windows has no date and no list.
- **Pull requests aren't marked "Coming next"** (Elisa, 16 Dec 2026): the PR tab is in every
  build since PR #123, so R1.0 has it.

**Pictures checked** on 20 Dec 2026, built with the real policy, in Chromium and WebKit at
375, 1440 and 1680 px: each tab shows only its own pictures, none is wider than the screen,
no sideways scroll, no request outside the site. Not at the other sizes.

**Checked** on 16 Dec 2026, built with the real policy, in Chromium and WebKit at 375, 1440
and 1680 px (the last with reduced motion): every button and step, the line with the mouse
and the keyboard, no sideways scroll (also at 768 px), no console message, no request outside
the site; and without JavaScript. Elisa tried it on a real phone, over Wi-Fi. Not checked with a
screen reader.

## Download button

"Get it for macOS", in the hero and in the last section, downloads the published release's
disk image directly, with two short lines under it, `ClueDiff <version> · <size>` and
`macOS, Apple Silicon`, no wider than the button.
"Try the demo" is next to it. The top bar's small button stays "Try the demo".

**After each release is published** (never before: the link would lead nowhere), change in
`site/index.html`, in one pull request, then deploy:

- both links: `releases/download/v<version>/ClueDiff_<version>_aarch64.dmg`;
- both lines under them: the version, and the size in MB (1 MB = 1,000,000 bytes) from
  `gh release view v<version> --json assets`.

`site/page.test.ts` checks that each link has its line with it, and that both name one version
and size. It doesn't
compare them with `package.json`, whose version is raised before the release exists.

## Facts to check before a release

- "Comparing and History work offline, and your code stays on your Mac…": nothing else goes
  online than the page names (Ask why through the user's own Claude Code or Codex, Pull
  requests through their own GitHub CLI and git, the plugins' installation from GitHub, the
  guide in their browser).
- git 2.45 or newer (`MIN_GIT_VERSION` in `src-tauri/src/git/runner.rs`).
- The working copy of the app still looks like the app.
- No lowest macOS version is on the page: not tested on an older one.

## Still open

- A screen reader and a real phone, see "Checked" above.
