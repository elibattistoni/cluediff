# ClueDiff design direction: Night Lens

The look of ClueDiff: colours, fonts, spacing, corners, icons, and the light and dark
themes. Chosen in T090 (R0.3) from three directions; this file is the reference that
T100 turns into design tokens and base components in code.

T100 put it in code (see "In code (T100)"); T110 rebuilt the comparison screen with it
(see "In code (T110)").

## Character

- **Dark first.** A deep blue-black that is easy on the eyes during long reviews. Dark is
  the reference theme: designed and checked first. The light theme uses the same rules.
- **Rounder and roomier** than a classic diff tool: 10 px corners, 32 px rows in lists.
- **A and B have their own colour.** Side A is orange, side B is sky blue, from the picker
  in the toolbar to the diff headers, so you always know which side you are looking at.
  They are the app icon's colours: orange on the left (old), blue on the right (new).
- **One accent** (periwinkle blue) for focus, the selected file and the few controls that
  need it. Everything else is greys.
- **No decoration:** no gradients, no glow, no coloured borders on cards. Hairline borders
  separate areas; shadows only on things that float (menus, popovers).

References: Raycast (dark, rounded, product feel) and GitKraken (bold colour on dark).
Nothing is copied from them.

## Themes

The app follows the system setting (light or dark). A manual choice can come later.

## Colour

All values are final. Every text colour reaches at least **4.5 : 1** contrast on the
background it sits on, the diff tints included.

### Base

| Token | Use | Dark | Light |
|---|---|---|---|
| `bg` | Main background: the diff, empty states | `#0B0D12` | `#FFFFFF` |
| `panel` | Toolbar, sidebar, diff headers, collapsed lines | `#10131A` | `#F4F5F9` |
| `raised` | Controls: buttons, pickers, inputs | `#171B24` | `#FFFFFF` |
| `border` | Hairlines between areas, control outlines | `#232838` | `#E1E4EC` |
| `text` | Main text and code | `#E8EAF0` | `#121521` |
| `muted` | Secondary text, line numbers, folder names, icons | `#9AA1B3` | `#585F73` |
| `unchanged-text` | Names of unchanged files under "All" (between `text` and `muted`) | `#BDC2CE` | `#383E4E` |
| `accent` | Focus ring, checkboxes, links | `#7AA2FF` | `#3B5BDB` |
| `accent-text` | Text on an `accent` background | `#0B0D12` | `#FFFFFF` |
| `selected` | Selected row (e.g. the open file) | `#1C2540` | `#E8EDFD` |
| `error` | Error text | `#FF6B81` | `#C92A48` |
| `error-bg` | Error box background | `#2A1220` | `#FCEBEE` |

### Sides A and B

| Token | Use | Dark | Light |
|---|---|---|---|
| `side-a-bg` / `side-a-text` | The "A" badge | `#3A2216` / `#FF8A2A` | `#FDEBE0` / `#B23C00` |
| `side-b-bg` / `side-b-text` | The "B" badge | `#0F2F45` / `#85D8FF` | `#E0F2FB` / `#005A86` |

Chosen in T136 from three options (keep violet/teal, follow the icon, change the icon
back), so the app and its icon use the same pair. Until then A was violet and B teal.

- **Why orange and blue:** it's the colour-blind-friendly pair (see "Accessibility
  rules"). With simulated deuteranopia, A and B differ by 24 (dark) and 23 (light); the
  violet and teal reached only 8 and 18. Distances here compare the letter colours
  (`side-a-text`, `side-b-text`, the syntax and kind colours) in OKLab × 100, with normal
  vision unless deuteranopia is named (simulated with the Machado 2009 matrix, severity
  1). As a rough guide, about 2 is the smallest difference people notice and above 10
  is clearly different.
- **Not the icon's first colours:** until T131 the icon's panes were `#FFB38A`
  (`syntax-type`) and `#7AA2FF` (`accent` and `renamed`), so a B badge in the icon's blue
  would look like the focus ring. The badges got shades of their own: with normal vision,
  A is a stronger orange than `syntax-type` (distance 11 in dark) and B is lighter and
  greener than `accent` (distance 14 in both themes). Since T131 the icon uses the dark
  badge letter colours, `#FF8A2A` and `#85D8FF` (see "App icon").
- **Known limit:** in light, an orange dark enough for 4.5 : 1 turns brown, so with
  deuteranopia the A badge is near `syntax-type` (distance 5). The letter on the badge
  tells them apart. Violet and teal had the same kind of overlap inside the code: B was
  almost `syntax-string` (distance 1 in light, normal vision). The light modified badge
  turned yellow for the same reason (see "Change kinds").

### Change kinds (file list badges)

| Token | Badge | Dark | Light |
|---|---|---|---|
| `added` | + added | `#3DDC97` | `#0B7A52` |
| `deleted` | − deleted | `#FF6B81` | `#C92A48` |
| `modified` | • modified, ⇄ type changed | `#FFC857` | `#F0B400` |
| `renamed` | → renamed, two squares copied | `#7AA2FF` | `#3B5BDB` |

The badge is the kind's symbol in that colour on a 12 % tint of the same colour (hex +
`1F`), in a pill 20 × 18 px with 6 px corners. The symbols are icons (see "Icons"), drawn
at 12 px with a 3-unit stroke (1.5 px, close to the weight of the bold letters they
replace); the dot is filled.

**Symbols, not letters (T137):** the badges used to show `git status` letters (A, D, M,
R, C, T), but **A** meant *added* here and *side A* everywhere else. Kinds that share a
colour have different shapes, so every kind stays readable without colour; screen
readers and the tooltip give the word ("added", "type changed"). Checked in light, dark
and grayscale.

In light, the symbol uses a darker shade (`added-text` `#0A6C49`, `deleted-text`
`#B22540`, `modified-text` `#6E4B00`, `renamed-text` `#2E50D9`): on its tint inside a grey
or selected row the colours above reach only 3.9–4.4 : 1, and the light modified yellow
far less.
The darker shades reach at least 4.65 : 1 on every row (the deleted badge on a selected row). In dark, `*-text` is the kind
colour itself. A test checks this on the token values (`src/styles/tokens.test.ts`).

The light modified badge is a bright yellow tint under a dark brown mark since T136. Before, it was
`#8F6200` with a `#805800` letter: a grey-beige tint and an olive letter that looked
muddy, and with deuteranopia the letter was close to the orange A side badge (distance
3.7; now 8.9). It was picked from four shades on the T136 canvas. Type changed keeps
sharing modified's colour: it is rare, and the shape (⇄, not •) tells them apart.

### Diff

| Token | Use | Dark | Light |
|---|---|---|---|
| `diff-added-line` | Whole added line | `#0E2620` | `#E7F6EF` |
| `diff-added-word` | Changed words on an added line | `#134030` | `#CDECDD` |
| `diff-deleted-line` | Whole removed line | `#2A1220` | `#FCEBEE` |
| `diff-deleted-word` | Changed words on a removed line | `#4A1C2D` | `#F8D4DB` |
| `diff-filler` | The empty side across from an added or removed line | `panel` | `panel` |

Changed-word marks have 3 px corners.

Every changed line also carries a **change marker** next to its line number: `−` on a
removed line (left side), `+` on an added line (right side), in the `deleted` / `added`
colour, Geist Mono 11.5 px. The marker says what happened without relying on colour (see
"Accessibility rules").

### Syntax (for T120)

| Token | Dark | Light |
|---|---|---|
| `syntax-keyword` | `#C4A7FF` | `#7031D6` |
| `syntax-string` | `#7EE7C3` | `#0A6250` |
| `syntax-function` | `#8FB0FF` | `#2F4FC9` |
| `syntax-type` | `#FFB38A` | `#8F4200` |
| `syntax-comment` | `#9AA1B5` | `#555B6E` |
| everything else | `text` | `text` |

All five reach 4.5 : 1 on `bg` and on all four diff tints, in both themes.

What gets which colour (`src/syntax.ts`): keywords, `true`, `false`, `null` and `this`;
strings and regular expressions; names of called and defined functions, class methods,
CSS functions (`calc()`) and macros; type, class and tag names (JSX, CSS selectors);
comments. Numbers and their units (`px`, `%`), variables, properties, object-literal
methods and operators keep `text`. Markdown: headings like keywords (weight 600), links
like functions, inline code like strings, the marks (`#`, `*`, `>`, backticks) like
comments; emphasis is italic, strong text 600; the text of code blocks stays `text`.

## Type

| Role | Font | Size / line height | Weight |
|---|---|---|---|
| Title (empty state, dialogs) | Geist | 24 / 30 px, letter spacing −0.01 em | 600 |
| Section heading | Geist | 15 / 20 px | 600 |
| Body, controls, file names (base) | Geist | 13 / 18 px | 400; 600 for the selected file |
| Labels, counts, secondary text | Geist | 12 / 16 px | 400–600 |
| A/B badges | Geist | 11 px | 700 |
| Code | Geist Mono | 12.5 / 22 px | 400 |
| Line numbers | Geist Mono | 11.5 / 22 px | 400, `muted` |

**Bundle the fonts with the app** (woff2 in the frontend), don't load them from Google
Fonts: the app's CSP is `default-src 'self'`, and the app must work offline. Geist and
Geist Mono are under the SIL Open Font License; ship the licence file with them. Fallback
stack: `Geist, system-ui, sans-serif` and `"Geist Mono", ui-monospace, monospace`.

## Spacing and sizes

Spacing follows a 4 px grid: **2, 4, 6, 8, 12, 16, 20, 24, 32, 48**.

| Element | Size |
|---|---|
| Toolbar (also the window's title bar) | 52 px tall, 16 px side padding, 10 px between items |
| Buttons and pickers | 30 px tall, 10 px side padding, 8 px between icon and label |
| Icon-only button | 30 × 30 px |
| Sidebar | 272 px wide; rows 32 px tall, inset 8 px from the edges |
| Diff header | 40 px tall, 14 px side padding |
| Code line | 22 px; line-number column 44 px |
| Collapsed unchanged lines | 30 px bar in `panel`, centred `muted` text |

## Corners

| Element | Radius |
|---|---|
| Buttons, pickers, list rows, cards, code boxes | 10 px |
| A/B badges, kind badges | 6 px |
| Menus, popovers, dialogs | 12 px |
| Changed-word marks | 3 px |
| Count pills | fully round |

## Icons

Outline icons on a 24 px grid, **2 px stroke**, round caps and joins, drawn in
`currentColor`. Shown at 14–16 px in controls (`muted` next to text, `text` on
icon-only buttons), and at 12 px with a 3-unit stroke in kind badges. The style matches
the open-source Lucide set (ISC licence), a good candidate for T100. Icons in use so
far: repository (folder), branch, worktree, commit, refresh, wrap lines, "compare to"
arrow, chevron, collapse; for change kinds: plus, minus, filled dot, arrow, left-right
arrows, copy.

## App icon

Chosen in T130 from four directions (two lenses, two panes, a magnifier, a split "C"):
**two side-by-side panes**, the old side orange on the left and the new side blue on the
right, each with four code lines; the second and third lines differ between the sides.
The lines are mirrored: the old side's end at the middle gap and the new side's start
there. With both sides left-aligned the icon looked shifted left, though it measured
centred (the empty ends of the lines sat on the right, next to the tile's edge).

Since T131 the second line of the new side is **the clue**: a mid-blue row (dark until
T132) across the whole pane with the line in the pane's blue, like a highlighted line in the diff. It gives the
icon a point the eye goes to first, and says what ClueDiff does: it shows which line
matters.

| Part | Colour |
|---|---|
| Tile (rounded square) | `panel` dark `#10131A`, 8 px `border` `#232838` at 1024 px |
| Old side (left pane) | `#FF8A2A` (dark `side-a-text`) |
| New side (right pane) | `#85D8FF` (dark `side-b-text`) |
| Code lines | `#10131A` |
| Clue row / its line | `#2B6A94` / `#85D8FF` |

- **Why not violet and teal** (the A/B colours until T136): violet with teal or cyan is
  the common scheme of diff and git tools (in Dec 2026: the Sublime Merge, Perforce and
  Kaleidoscope sites), so the icon would blend in with them. Orange left, blue right
  follows a diff's usual order (removed on the left, added on the right) with the
  colour-blind-friendly pair from "Accessibility rules". None of the 10 diff and git
  tools looked at uses two panes as its logo. Since T136 the A/B badges use the same
  pair; until T131 they were shades of their own, then the icon took their dark-theme
  colours (see "Sides A and B").
- **Second round (T131)**, after a design critique: the icon showed "diff" but nothing
  of "clue", had no focal point, and its colours weren't the app's. Four variants were
  compared on a canvas (the app's colours only; the clue row on the mirrored lines;
  three left-aligned lines with the clue row; dark panes with coloured lines), then
  three shapes of the clue row (a stronger tint, a dark row, a mark around the line
  only), each also in a mock Dock between real macOS icons. Chosen: the mirrored lines,
  the app's colours and the **dark row**, the only clue still visible at 64 and 32 px.
  Not chosen: left-aligned lines, which would bring back the shift T130 fixed; dark
  panes, which almost merge with the dark tile in the Dock and at 32 px; the tint and
  the mark, which fade below 128 and 64 px.
- **Mid-blue row (T132):** on the product page the dark row (`#0F2F45`, dark
  `side-b-bg`) almost merged with the dark tile (contrast 1.3 : 1), so it read as a gap
  cutting the pane in two, not as a highlighted line. The row and the line on it can't
  both be far from the pane: the line is the pane's blue, so a lighter row stands out
  more from the tile but less from its line. Four mid blues were compared at 1024 to
  16 px, in a mock Dock and in the page header, on a dark and a light background.
  Chosen: `#2B6A94`, the only one at 3 : 1 or more (the WCAG minimum for shapes) both
  against the tile (3.2 : 1) and against the pane and its line (3.7 : 1). Not chosen:
  `#1F5A80` and `#24618C` (2.5 and 2.8 : 1 to the tile, still close to a gap) and
  `#3478A6` (3.0 : 1 to the line, which starts to fade at 16 px).
- **Why the app's colours:** the product page shows the A and B badges next to the icon,
  where `#7AA2FF` (periwinkle) against `#85D8FF` (sky blue) showed. The saturated orange
  also holds up better next to other Dock icons than the old pastel `#FFB38A`.
- **One light-and-dark icon:** the tile is dark on any desktop; it was checked on a dark
  and a light background.
- **Grid:** the macOS layout, a 824 px tile inset 100 px on a 1024 px canvas; corner
  radius 185 px. The 8 px border is centred on the tile's edge, so the transparent
  margin to its outer edge is 96 px. Tauri doesn't add the tile or the margin, so the
  source has both.
- **Small sizes:** scaled down, the icon blurs at 16 px (the two panes read as one
  orange-and-blue block); at 32 px both panes, the lines and the clue row are clear. So
  16 and 32 px have **separate drawings** (T131), for the website's browser-tab icon and
  anywhere else that small: the tile fills the whole square (no transparent margin, which
  would cost a fifth of the pixels), panes and lines sit on whole pixels, three lines per
  side at 32 px and the 16 px lines 1 px thick. The macOS app doesn't use them: the
  `.icns` file holds the scaled-down main icon.

**Source and generated files:** `src-tauri/icons/app-icon.svg` is the source of the app's
icon files; `app-icon-32.svg` and `app-icon-16.svg` next to it are the small drawings,
written by hand (change all three together). For the website: one `favicon.ico` holding
a 16 px image rendered from `app-icon-16.svg` and a 32 px image from `app-icon-32.svg`
(a 16 px browser tab has 32 pixels on a Retina screen), so the browser picks the drawing
that fits the screen. No SVG favicon: browsers that support one use it at every pixel
density, so standard screens would get the 32 px drawing shrunk to 16 px, its lines on
half pixels. Every other file in `src-tauri/icons/` is generated from `app-icon.svg`
with

```sh
npx tauri icon src-tauri/icons/app-icon.svg
```

then remove the `android/`, `ios/` folders and `64x64.png` it also writes: the app is
desktop-only and `tauri.conf.json` doesn't list them. Change the SVG, never the PNGs.

## Elevation

- Areas are separated by 1 px `border` lines, not shadows.
- Only floating things get a shadow: menus and popovers
  `0 1px 2px rgb(0 0 0 / 0.06), 0 16px 40px rgb(0 0 0 / 0.12)` (in dark, use 0.4 and
  0.5 alpha so the shadow stays visible).

## Accessibility rules

- Text at least 4.5 : 1 on its background, small grey labels included.
- **Never colour alone.** Green and red look almost the same to people with red–green
  colour blindness: simulated deuteranopia (the most common form) brings the line tints
  down to a 1.01 : 1 (light) and 1.06 : 1 (dark) difference, about none. So:
  - kind badges carry a symbol (+ − • ⇄ → and two squares), a different shape for kinds
    that share a colour;
  - changed lines carry a `−` or `+` change marker (see "Diff");
  - in the side-by-side diff, removed lines are always on the left and added lines on
    the right.

  The tints only show *where* the changes are, which still works for everyone, since a
  tinted line stands out from `bg`. Making the greens and reds lighter or darker was
  tested and doesn't fix it for deuteranopia. A later option: a "colour-blind friendly"
  setting with blue for added and orange for removed.
- Keyboard focus: 2 px `accent` ring with 2 px offset, on every control.
- Icon-only buttons have an accessible name (`aria-label`).

## Examples

The canvas "ClueDiff — design directions" (a private Claude artifact, shared on request)
shows the comparison screen in both themes, with this spec sheet: board "C — Night Lens".
In short, the comparison screen uses the tokens like this:

- **Toolbar:** `panel` background, `border` line below. Repository name in 600 weight.
  Two pickers (`raised`, `border`, 10 px corners), each starting with its A or B badge,
  then the branch or worktree icon, the name and a chevron. An arrow icon between them.
  "Wrap lines" and Refresh on the right. Let the starting commit label use the space
  available up to 48ch. At desktop widths, long names shorten before the controls
  wrap. Hover either side for the full name or an explanation of the fixed commit.
- **File list:** `panel` background. "Changed files" label in `muted` with a count pill.
  Each row: kind badge, file name, folder in `muted`. The open file has the `selected`
  background and 600 weight.
- **Diff:** `bg` background. Header with the side's badge, branch name and path in
  `muted` Geist Mono. Changed lines get the line tint and a `−` or `+` marker; changed
  words the stronger word tint. Unchanged stretches fold into a "34 unchanged lines" bar.

## For T100: token names

CSS custom properties with the names above, set on `:root` for light and in
`@media (prefers-color-scheme: dark)` for dark: `--bg`, `--panel`, `--raised`,
`--border`, `--text`, `--muted`, `--accent`, `--accent-text`, `--selected`, `--error`,
`--error-bg`, `--side-a-bg`, `--side-a-text`, `--side-b-bg`, `--side-b-text`, `--added`,
`--deleted`, `--modified`, `--renamed`, `--diff-added-line`, `--diff-added-word`,
`--diff-deleted-line`, `--diff-deleted-word`, `--syntax-keyword`, `--syntax-string`,
`--syntax-function`, `--syntax-type`, `--syntax-comment`, plus `--font`, `--mono` and
`--radius` (10 px), `--radius-small` (6 px), `--radius-large` (12 px).

## In code (T100)

- **Tokens:** `src/styles/tokens.css`, the names above plus type (`--text-body`,
  `--text-code`…), spacing (`--space-4` … `--space-48`), sizes (`--control-height`,
  `--row-height`…), `--radius-mark` and `--shadow-float`. Components use only these
  variables, never raw colours. Page defaults and the focus ring: `src/styles/base.css`.
- **Fonts:** `src/assets/fonts`, from the official vercel/geist-font release; source,
  checksums and how to update them in its `README.md`. Not the `geist` npm package: it
  requires Next.js.
- **Base components:** `src/ui` (import from `./ui`): `Button` (also a toggle with
  `pressed`), `IconButton` (needs a `label`), `Dropdown` (T110), `SelectList`, `Tabs`,
  `Toolbar`, `SideBadge`, `KindBadge`, `CountPill`, `Tag` (T110), `Splitter` (T135), and
  the icons.
- **Keyboard:** every control is reachable with Tab and shows the focus ring. `SelectList`
  and `Tabs` are one Tab stop each; arrows, Home and End move inside them
  (`src/ui/keyboard.ts`, tested).
- **Icons:** copied from Lucide into `src/ui/icons.tsx`, no dependency. Lucide's licence
  (ISC, and MIT for icons from Feather) is `src/ui/icons-LICENSE.txt` and must stay with
  them.

## In code (T110)

The comparison screen (`src/App.tsx`, `src/DiffView.tsx`) as in "Examples":

- **A/B pickers:** `Dropdown` (`src/ui/Dropdown.tsx`), our own menu instead of the
  native `<select>`, so the menu can show icons, tags and groups. Each option has its
  worktree or branch icon, tags ("opened", "main worktree", "current", from
  `sideOptions` in `src/compare.ts`) and, when the other side picked it, that side's
  badge. The menu is 12 px corners with the float shadow; the picked option has a check.
- **Dropdown accessibility:** a WAI-ARIA "select-only combobox". Focus stays on the
  dropdown; the menu is a grouped listbox; the active option is announced through
  `aria-activedescendant`. What keys, clicks and blur do is plain functions in
  `src/ui/dropdownState.ts` (on top of `dropdownKey` and `typeAheadIndex` in
  `src/ui/keyboard.ts`), tested without a browser: Down, Up, Enter, Space open; Up/Down,
  Home, End, Page Up/Down move; Enter, Space, Alt+Up pick; Tab picks and moves on;
  Escape closes without picking; typing letters within 500 ms jumps to the option that
  starts with them. Space is never part of a search, so it always picks. A click
  elsewhere or a window switch closes **without** picking, as a Mac menu does, so a
  stray click never reloads the diff. The active option is kept by key, so an option
  list that changes while the menu is open can't move it. Without options the dropdown
  is disabled: no Tab stop, no menu.
- **Side badge in the dropdown:** drawn over the dropdown's left padding but outside its
  element, and hidden from screen readers: the dropdown's name ("Side A") says it, and
  WebKit could otherwise read the letter as part of the value.
- **Menu placement:** below the dropdown, as tall as the room down to 16 px above the
  window's bottom, shifted left when it would pass 16 px from the right edge
  (`menuPlacement`); placed again when the window is resized or the options change. Keys scroll only the menu (`revealScrollTop`), never
  `scrollIntoView`, which also scrolls every container around it, the window included.
- **The window never scrolls:** `html` and `body` are `overflow: hidden`; only the
  panels scroll. Without it, Space with nothing focused scrolled the whole app in WebKit.
- **Open repository** stays enabled while the folder dialog is open (a second click is
  ignored): a disabled button loses the keyboard focus, and it didn't come back. With no
  tab it's the start screen's primary button, in the middle; with tabs it's a "+" icon
  button right after the last one (CD-391), with "Open repository…" as its tooltip and
  name. A tooltip, not a button that grows on hover, which would move the row under the
  pointer.
- **Start screen git line:** small and muted in the bottom-right corner while a git
  works, in the middle when none can be used (CD-391). The desktop app shows no tab row
  until a repository is open.
- **Focused tab:** the focus ring replaces the shown tab's underline, so one accent mark
  shows, not two (CD-391).
- **File list:** a "Changed files" heading with a `CountPill`, as tall as the diff
  headers; it names the sidebar for screen readers.
- **Diff headers:** side badge, the side's name, then the path in muted Geist Mono.
- **Focus in the diff:** the side that has the focus gets a 2 px `accent` line under its
  header, instead of a ring around its editor: the editor is as tall as the file, so a
  ring showed only in part. The line needs `:has()`; where it is missing (WebKit before
  Safari 15.4, macOS before 12.3) the ring stays.
- **Short diffs** fill the pane: both sides, their line-number columns and the line
  between them run to the bottom (`.merge` rules in `src/App.css`).
- **Divider between A and B (T135):** a 1 px `border` line between the sides: a border
  in the headers, then the line of the grab area over the diff (a line-endings notice
  in between runs across it). The grab area is 8 px wide with the `col-resize` cursor;
  on hover, focus and drag the line turns `accent` and 2 px wide, and keyboard focus
  adds the ring inside the grab area. Drag it to share the width; double-click or Enter
  puts it back. It is a WAI-ARIA "window splitter": a focusable `separator` whose value
  is A's percent ("A 40%, B 60%"), controlling A's editor. Left/Right move it 2 % of the
  width (10 % with Shift), Home and End to the narrowest A or B. Enter differs from the
  pattern on purpose: there it collapses and restores a pane, here it resets (Elisa's
  choice). A reset drops the width set by hand, so the start is worked out again at
  every width, and ends a drag still going on. A drag follows one pointer (another
  finger can't move or end it) and applies at most one position per frame; going up
  applies where the pointer went up at once, and a click without a move changes
  nothing. Each side keeps at least 160 px. It starts at
  50/50 for every file (Elisa's choice: no memory across files or restarts). For an
  added or deleted file the side without it stays, at its narrowest (Elisa's choice: the
  empty column shows the file is new or gone): hatched with thin `border` lines on
  `diff-filler`, without line numbers, and its header says "no file" in place of the
  path (short, to fit 160 px; the tooltip says it in full). Elisa's choice, after a
  "Not in main" note in the middle of the column looked lost. The other side gets the
  rest of the width; the divider pulls the empty side wider as usual. The logic is plain
  functions in `src/ui/splitterState.ts`, tested without a browser; `Splitter`
  (`src/ui/Splitter.tsx`) is generic, for the R0.4 left panel too. Layout: A's width in
  px, measured on the merge view without its scrollbar, goes to `--diff-a-width`, which
  sizes both the header grid and A's editor, so the headers stay above their side; the
  grab area sits over the merge view, outside its scroll, so it stays put while the
  diff scrolls. CodeMirror lines the rows up again on its own when wrapped lines change
  height.
- **Change markers:** drawn by CSS on CodeMirror's change gutter (one marker per
  changed line), 16 px wide (`--change-marker-width`), on the line tint, in
  `deleted-text` / `added-text`. `src/styles/tokens.test.ts` checks they reach
  4.5 : 1.
- **Stacking:** CodeMirror's gutters use `z-index: 200`, so the diff area is
  `isolation: isolate` and menus sit at `z-index: 300`.

## In code (T150, Refresh)

- **Nothing blanks on Refresh:** `useAsync` takes a `reload` value (the Refresh counter,
  or the comparison for the open file). When only it changes, the last result stays on
  screen with `reloading: true` until the new one arrives; changing A, B, the
  repository or the Ignored toggle still shows "Comparing…". An error replaces the kept
  result, and an older result never comes back after one. The file tree stays mounted,
  so its focused row keeps the focus (or the tree's Tab stop takes it if the row went
  away, as `Tree` already does).
- **Under "All" (T180):** folder listings belong to one comparison, and a Refresh makes a
  new one. `Listed` remembers what was compared (`sides`: A, B, the Ignored toggle); for
  a new comparison of the same sides, `shownListings` shows the last comparison's
  listings for each folder until it is listed again, while the requests follow only the
  new comparison's own state. So the rows, the selection, the focus and an open
  unchanged file stay; its contents are kept like the diff's (`reload` = the
  comparison). Other sides start from none; `sides` includes the repository, and
  opening a repository clears the listings (branch names repeat across repositories).
  A kept listing is dropped as soon as its folder is answered again, even with an
  error, so it never comes back on a retry or a later Refresh; a folder deferred
  (`later`) keeps it. It leaves out files the new comparison lists as changed (B's
  side of a rename or copy), so none shows twice. A Refresh lists again every kept
  folder, open or closed, outermost first (`keptToRelist`): a compact row
  (`docs/api`) asks only for its innermost folder, but its outer ones decide its
  shape, and a closed folder may hold the selected file. A folder answered as
  missing drops what is kept inside it. The folders of the unchanged file shown
  stay open (`openedFor`) even when they no longer hold changed files, unless the
  user closed one. The list is `aria-busy` while any folder listing loads.
- **Busy state:** the list and the diff get `aria-busy`, and the Refresh icon turns
  (`.refreshing`; dimmed instead with reduced motion). The button stays enabled: a
  disabled one would drop the focus.
- **Unchanged file:** `TextDiff` rebuilds only when a text differs, so the view, its
  scroll (both ways), its unfolded lines and the focus stay as they are.
- **Changed file (`src/scrollAnchor.ts`):** the first line at the top of each side, the
  px scrolled into it and its drawn height are read **as the view scrolls** (only the
  vertical scroller's events, not the editors' sideways ones), and again after the layout
  changed without a scroll (Wrap lines, the divider, the window size: CodeMirror's
  `geometryChanged`, read in the next frame, once for both sides: not inside either
  editor's update, since reading one side can make the merge view update the other). Not when the old view is destroyed: by
  then React has applied the new layout (e.g. A wider once B lost the file) and the
  lines have wrapped again. After the
  rebuild, that line is found in the new text by content (Elisa's choice, over the line
  number or the px offset), **without a full diff**: a diff can take seconds on a large
  repetitive file, or give up past its scan limit and call a whole range changed (both
  found in the Codex reviews of PR #47). Lines both texts share at the start and the end
  map exactly; in between, a line goes to the same line of text whose ±3 neighbours
  match best, the nearest to its expected place on a tie. The expected place follows the
  nearest line (within 500) that appears once in each version, so a duplicated block
  isn't confused with its copy when lines are added elsewhere. A changed line goes after its
  nearest unchanged line above (or before the one below), at its top. B's line is used,
  unless B shows a spacer at the top (A's lines deleted there) or has no text any more
  (the file was deleted): then A's. The scroll waits one frame, for the merge view to line
  the sides up, then uses `scrollIntoView` with `y: "start"` and a negative margin, as
  CodeMirror's own `scrollSnapshot` does. The first step goes at most as far into the
  line as CodeMirror thinks its text is tall (a spacer above it in the same line block
  doesn't count; if the text's part can't be told apart, to the line's top), so the
  line stays drawn; a second frame measures
  it and applies the offset, scaled if it now wraps into another height. A focused editor gets the focus back, its cursor
  on the same line and column, but only if nothing else took the focus. Lines the user
  unfolded fold up again (Elisa's choice: acceptable for now). The view scrolls in
  `.merge`, not in `.cm-mergeView`.
- **Busy diff:** the diff also gets `aria-busy` while its file loads, e.g. when a Refresh
  removed the open file and the next one opens.

## In code (T180, Files tab)

Elisa's choices of 5 Dec 2026 (Notion T180):

- **No icon column yet:** the Files, History and PRs column comes with T190 (History,
  see below); one icon alone looks like a stray button. The panel's header says "Files"
  with the count of changed files.
- **Folder tree** (`src/fileTree.ts`, drawn by `Tree` in `src/ui/Tree.tsx`): folders
  first, then files, by name (case ignored, numbers by value). A folder that holds only
  one folder shares its row (`src-tauri/src/git`), like VS Code's compact folders. Rows
  are the list's 32 px rows, indented 16 px per level; a folder has a 12 px chevron
  (down when open, right when closed) and its file count in `muted` at the end. A file
  inside sits under its folder's name. Every folder starts open; closed ones are
  remembered by path until another repository is opened. A merged row is closed when
  any folder it stands for is (closed before a Refresh merged it), and opening it opens
  them all; closing it remembers its last folder, so its files stay hidden if a Refresh
  splits the row. The first file in tree order is selected by default.
- **Keyboard:** a WAI-ARIA tree, one Tab stop (`src/ui/treeState.ts`, tested). Up/Down,
  Home and End move, and select a file as they reach it, like the list did; Right opens
  a folder or goes into it, Left closes it or goes to the folder above; Enter and Space
  select a file or open and close a folder. Tab into the tree lands on the selected
  file when it is shown, else on the first row; the row last focused is forgotten when
  the focus leaves. Rows are flat with `aria-level`, `aria-setsize` and `aria-posinset`
  (as VS Code's tree), not nested in `group`s (Codex review of PR #37: declined, one
  list keeps the keyboard simple; to check with VoiceOver). When the focused row goes
  away, the focus moves without scrolling to the row that now stands for it (a folder
  merged with its only folder once listed), else to the Tab stop: before T182, opening
  such a folder jumped to the selected file.
- **No redraw while resizing:** the file list is memoized with stable handlers, so a
  drag of the panel's edge redraws no row (measured: 34 row draws before, 0 after, for
  a 2-step drag of 17 rows in the demo).
- **Resizable panel:** the T135 `Splitter` on the panel's right edge, from 200 px to
  half the window, remembered across restarts; Enter or a double-click puts it back to
  272 px. The panel's border is the splitter's line (border-box), so the edge stays 1 px.
- **Ignored toggle** (PR 2 of T180): a second header row under "Files", with the toggle
  **Ignored** (`Button` with `pressed`, eye icon, tooltip "Show ignored files"). Off by
  default and off again each time a repository is opened; disabled when neither side is a
  worktree. Turned on, the comparison runs again with the ignored names.
- **Ignored rows** (Elisa's choice of 5 Dec 2026): in their folders, after the changed
  files (ignored folders, then ignored files), name in `muted`, a dashed circle (Lucide
  "circle-dashed", `muted`, no tint) in the kind badge's place. An ignored folder is one
  row with a final `/` and no chevron: it is never walked. The rows get the keyboard focus
  (`aria-disabled`, so screen readers read them) but are never selected or opened; no
  hover tint, no hand cursor. Folder counts stay changed files only, and a folder holding
  only ignored names shows no count. When both sides are worktrees, a name only one side
  ignores has that side's `SideBadge` at the row's end; with one worktree side, none. The
  circle, the name and the badge share one tooltip (`ignoredTooltip`), e.g. "Ignored in B
  only, not in A. Listed by name only: never opened or compared.": the badge alone wasn't
  clear (Elisa, 5 Dec 2026). An
  ignored folder is hidden only behind a folder row that holds changed files; a folder
  row made only of the other side's ignored names leaves it its own row. Ignored rows
  have `aria-disabled` and no `aria-selected` (only selectable rows say it).
- **Cut short** (Elisa's choice): a notice above the tree, like "Not compared". Past the
  backend's size limit (10,000 names or 1 MiB per side): "Ignored names cut short in B:
  showing the first 10,000." When an ignored folder that holds tracked files had too many
  entries to list (the names kept aren't the first ones; Codex review of PR #40): "Ignored
  names cut short in B: a folder with tracked files had too many entries to list them
  all."
- **Changed | All** (PR 3 of T180, Elisa's choices of 6 Dec 2026): a two-part switch
  (`Segmented`, a radio group with one Tab stop; Left/Right or Up/Down move and turn an option on)
  before **Ignored** in the same row; the option that is on looks like a pressed toggle.
  Like Ignored, it is kept across a Refresh and a change of sides, and back to "Changed"
  each time a repository is opened. Ignored works the same under both: its names show in
  open folders, after the files.
- **Under "All"** the tree adds B's folders and unchanged files, listed from the
  comparison's snapshot as folders open: the top and every open folder, in one call.
  Unchanged files sit among the changed ones by name, with an empty slot in the kind
  badge's place (screen readers hear "unchanged") and their name in `unchanged-text`, in
  `text` when selected (T182, Elisa's choice of 7 Dec 2026: quieter than a changed
  file, still apart from an ignored one). A folder with changed files starts
  open; any other starts closed, and opening it lists it. A folder shares a row with its
  one folder only once its listing is complete. While a folder loads, or when its listing
  was cut short or failed, a muted note row closes it ("Loading…", "Some entries aren't
  shown: this folder has too many to list.", or the error); notes get the focus but are
  never selected. One call goes at a time; a folder the call's limits left for later stays
  "Loading…" and is asked for again in the next call. Opening a folder again after its
  listing failed asks for it again. Folder counts stay changed files only.
- **An unchanged file** opens in one read-only pane (Elisa's choice), full width: a
  header with its path and "Unchanged: same in A and B" at the end, then B's content
  with syntax colours and no diff colours (`FileView` in `DiffView.tsx`). Binary or too
  large: a notice, as in the diff.
- **Markdown files, formatted** (CD-491, Elisa's choices of 30 Dec 2026): a **Diff | Formatted**
  switch at the end of B's header (**Text | Formatted** for an unchanged file), also in the PR
  tab. Formatted shows the whole of B as a page (`MarkdownFile`, on the description's
  formatter), under B's header alone; the diff stays in the page, hidden, so it keeps its place
  and an Ask why card with something to lose. Every file opens in Diff, so changes are never out
  of sight unasked; a Refresh keeps the choice, unless an unchanged file has changed (its diff
  shows) or the other way round (its text shows). As safe as a description (no HTML, link or
  picture), except that HTML comments and code blocks' labels show: in a file such as `SKILL.md`
  they can hold instructions for an agent. The "---" settings at the top are a code block. No
  switch when B is missing, binary or too large. With it, a side can't be dragged under 200 px
  (others: 160), so the switch stays whole. Limit: 262,144 characters, above which a note says
  it's too long. Measured in WebKit on an Apple Silicon Mac, drawing and layout: this folder's
  `architecture.md`, repeated up to the limit, takes 55 ms; the worst text tried (65,000
  one-letter list items) 7 s, once.

## In code (T190, History tab)

Elisa's choices of 6 Dec 2026 (Notion T190):

- **Icon column** (`IconTabs`, `src/ui/IconTabs.tsx`): a 40 px strip at the window's left
  edge, outside the resizable panel (the panel's `Splitter` measures only the panel and
  the diff). Icons only, 20 px, Lucide "files", "rotate-ccw-clock" (its deprecated name in
  Lucide 1.86.0 is "history") and "git-pull-request"; the name in a tooltip and as the
  tab's accessible name. Selected: accent icon on the `selected` tint and a 2 px accent
  bar on the left edge. PRs was shown but disabled (half opacity, like a disabled button),
  "Pull requests (coming later)", until the PR tab was finished (next section). A WAI-ARIA vertical tab list with one Tab stop:
  Up/Down (wrapping), Home and End move and switch at once; a disabled tab gets the
  focus but is never selected, and points to no panel. The panel is the tab panel, one
  for Files and History, so the Files part stays the same element (Codex review of PR
  #50 suggested a panel each: declined for that reason).
- **History view:** the panel splits in two halves, each scrolling on its own: the
  commits on top, the Files part (header, Changed | All, Ignored, tree) below. Half and
  half to start; a splitter between them (Elisa's choice, 6 Dec 2026, after trying half
  and half) is dragged, or moved with Up and Down (Shift: 10 %), Home and End, each half
  at least 120 px. Enter or a double-click puts it back to half. Remembered across
  restarts as a share of the panel's height (`cluediff.historyShare`), like the panel's
  width. It is the same `Splitter`, `orientation="horizontal"`. The Files part
  is the same element in both views, and the one that scrolls in both (the panel never
  does), so switching keeps the tree's focus, folders and scroll; the History half is drawn the first time it is shown, then only hidden, so its
  list and scroll stay too.
- **Branch picker** above the list ("History" and a dropdown, as tall as the Files
  header): the opened worktree's branch (or its detached commit) first, tagged
  "opened", then local and remote branches. Clicking a commit changes A and B, never the
  list.
- **Rows** (`VirtualList`, `src/ui/VirtualList.tsx`): two lines, 48 px: the summary; then
  the short id (mono), the author and a relative date ("3 h ago", `relativeDate` in
  `src/history.ts`), muted, `text-label`. Both lines are cut with "…"; the row's tooltip
  has the summary, id, author and the full date ("6 Dec 2026, 12:23", this computer's time
  zone). The selected row has the list's selected tint.
- **Only the rows in view are drawn** (plus 8 above and below): a WAI-ARIA listbox with
  one Tab stop and `aria-activedescendant`, since rows out of view aren't in the page.
  The selected row is always drawn, so the active descendant exists. Up/Down, Page Up/Down,
  Home and End move the selection and scroll it into view; each move compares that
  commit, like the tree selects files as the keys reach them. Reaching the list with Tab
  scrolls the selected row into view too (not a click, which would move the list under
  the pointer). With nothing selected, Tab makes the first row in view the active one
  (announced through `aria-activedescendant`, ringed) without selecting it, since that
  would change A and B; a key then moves and selects as usual, Enter or Space selects it
  (Codex review of PR #50, round 2). While more may come,
  `aria-setsize` is -1. Measured in the demo (5,002 commits): 25 rows in the page, and
  200 jumps to random places each drawn within the next frame (33 ms for the two frames
  the measure waits).
- **Pages:** 200 commits, the next 200 asked for when the drawn rows come within 50 of
  the end, with a "Loading…" row (hidden from screen readers: the list is `aria-busy`).
  Later pages pass the first page's newest commit as `rev` with `skip`, so new commits
  don't shift them. A failed page shows the error under the list with "Try again"; it is
  not retried on its own. Refresh loads the first page again and keeps the later ones
  when it lists the same commits of the same repository and branch (else the list starts
  over from 200), and when one small request (the last loaded commit and the one after)
  shows the list still ends the same way: a shallow clone fetched deeper or cut shorter,
  or a rewritten history, starts over (Codex review of PR #50, rounds 1 and 2). A late
  answer for another repository or branch is dropped.
- **A click** sets A = the first parent (also for a merge) and B = the commit. Each
  dropdown then starts with a "Commits" group (commit icon): B `<short id> <summary>`, A
  its parent the same way (only the short id when the parent isn't listed yet), or
  "Nothing (first commit)", the `empty` side. Picking anything else in a dropdown replaces
  its commit option. The list highlights the commit while B is still it.
- **Back to the pair before** (Elisa's choice, 6 Dec 2026): the first commit clicked
  remembers the A/B pair it replaced; a button "Back to main → agent/fix-login" (Lucide
  "undo-2") under the Files header, in both views, brings it back exactly: the options the
  dropdowns showed (commit options included), not "the default", which a Refresh can
  change (Codex review of PR #50). An option gone by then falls back to the default, and
  the label says so before the click: it is worked out from the options as they are now
  (`shownOption`, round 2). Further clicks keep the first pair; picking anything in a dropdown, or
  opening a repository, forgets it and hides the button. Cut with "…", in full in its
  tooltip.
- **Shallow clone:** when comparing a cut commit (`shallow`) with its parent fails, a
  notice says "This commit is where a shallow clone was cut: its parent may not be in the
  clone.", above git's error. Not instead of it: the failure can have another cause (a
  timeout), and only the backend could tell for sure (Codex review of PR #50).

## In code (T320, PR tab)

The lists of open and closed ones, the description with the commits beside it, what one
changes, whole or a commit at a time, Ask why on both, and the line about new commits. In
every build and in the online demo since 16 Dec 2026; until then it was behind the switch
for unfinished features ([build.md](build.md), "Unfinished features").

- **List** (`PullsPanel`, `src/PullsPanel.tsx`), in the place of the Files part: the header
  "Pull requests" and its count, the switch Open | Closed, the GitHub repository's name under
  it (in a fork it isn't the one the folder suggests), then a `SelectList` with History's
  rows: two lines, 48 px, the title, then number, author and relative date. A `Tag` says
  "draft", "merged" or "closed"; a closed draft is "closed". At most the newest 100 open ones,
  and the 30 closed ones updated last (the date their rows show): among the 30 created last,
  one merged today after months would be missing. A line below says so when there are more.
  `gh pr list --state closed` gives the merged ones too; with `--search` for the order, a
  repository that was renamed or that the user can't see gives an empty list and no error, so
  an empty answer is asked for again without it. The switch stays while a list loads or
  fails: it has the focus, and takes it when the user comes back to a list without rows.
- **Description** (`PullOverview`), in the place of the diff: title, number, author, the two
  branches and the date, then the text formatted as on GitHub (`MarkdownText`): headings,
  lists, tasks, tables, quotes, code, bold, italic, struck text. It is a stranger's text, so
  the parser (`@lezer/markdown`, already there for the diff's colours) only says where each
  piece is, and the pieces go on the page as text. A link isn't clickable: dotted underline,
  address in the tooltip. A picture is "[picture: …]", HTML stays as typed. A template's
  `<!-- … -->` hints are left out, hidden characters are shown. A table row has the cells
  written in it, never filled up to the header: a wide header with many short rows would
  freeze the app (Codex review of PR #113).
- **The commits beside it** (`PullCommitList`): below the description, or on its right when the
  area is at least 860 px wide, measured on the area and not on the window (a container
  query; WebKit before Safari 16 has none and keeps one column). A click shows that commit in
  the panel, which takes the focus; the only commit of a pull request shows the whole of it.
  They are there once downloaded, so only for one that is opened.
- **Opening one** (`OpenedPull`, `src/OpenedPull.tsx`), in the place of the list: click, Enter
  or Right (`SelectList`'s `onOpen`; its arrows only select). `usePullReview` holds its state,
  apart from the Files tab's A, B and file. Only the tree scrolls: a scroll around the whole
  panel would cut the commits' menu at its edge. Opening moves the focus to Overview, going
  back (the button or Esc) to its row in the list; when a clicked button goes away ("Try
  again", "All commits") the panel itself takes the focus, so Esc keeps working.
- **Its commits** (`pull_commits`, Rust `git/pull.rs`): those the repository doesn't have are
  downloaded by `git fetch`, by commit id, into a folder of ClueDiff's own that is deleted
  when the pull request is closed for newer ones (3 kept per tab), with the tab, or on quit.
  Nothing is written to the repository. It is the one git command allowed on the network:
  https to github.com only, no redirects, 180 s at most, the address built by ClueDiff and
  the ids taken from GitHub's list. The page sends the pull request's number, these two
  ids and which version of its title and description they came with (`version`), as in the
  list it shows: after a Refresh found newer commits, another base branch or an edited
  description, a click still opens what is on screen. An edited description alone downloads
  nothing again. `gh` gives git the sign-in;
  ClueDiff never reads it. The download borrows objects from ClueDiff's private view, never
  from the repository: git runs a command in the folder it borrows from, which would read
  the repository's own configuration.
- **What it compares** (`pull_files`): from where it split off (the merge base of the base
  branch and its newest commit) to its newest commit, as on GitHub; a commit with its first
  parent. At most the newest 250 commits are in the menu; a line says so. These comparisons
  have their own 4 places in memory, so they never push out the Files tab's.
- **A and B in the bar** (`PullSideLabel`) are labels, not menus.
- **Ask why** (`pullAsker` in `src/App.tsx`): the same button and card as in Files. The card
  names what goes with the lines (`AskReason`): the commit's message for one commit, the
  title and description for the whole pull request, also when it has a single commit. They
  are the ones of the overview, without the HTML comments it hides. "Copy for agent" names
  the pull request too.
- **New commits** (`newerPull`, `src/pulls.ts`): after a Refresh, when the list has another
  newest commit for the one opened, a row like "Reload"'s above the diff or the overview:
  "This pull request has new commits." and "Show it". It opens the whole of the new version, on
  the same file if it still changes it. No number: GitHub's list doesn't say how many, and
  after a force-push the commits are others, not more. Nothing shows when the list no
  longer has it (merged meanwhile), or when only its text or base branch changed.
- **"Open in GitHub"** is GitHub's mark in an icon button, the name in its tooltip (Elisa's
  choice of 15 Dec 2026). GitHub's logo rules allow the mark for a link to GitHub, unchanged
  and in black or white, hence its own token `--github-mark`.
- **No list:** one sentence on why (no remote on github.com, no GitHub CLI, not signed in, no
  connection) and what to do, with the command to run.
- **When it asks GitHub:** for the list on screen only (`usePullLists`), each time the tab is
  opened or the switch changed, and on Refresh or ⌘R while it is shown. Meanwhile that list's
  last answer stays. An automatic refresh never asks.
- The Files part and the diff stay in the page, hidden, so switching back keeps the open
  file and its scroll.

## In code (T181, line counts)

- A changed file's row ends with `+12 −3`: `.line-counts` in `src/App.css`, label font, the
  numbers in `--added-text` and `--deleted-text` (the diff's green and red, with the
  contrast those tokens already have). It is at the row's end, like a folder's file count
  and the "ignored in one side" badge, and never wraps.
- Screen readers read "12 lines added, 3 removed" (`countsLabel`) instead of the signs,
  which are hidden from them; the same text is the tooltip.
- Nothing is shown while a file's counts load, and for a file with none (binary, too large,
  unreadable, or past the first 300): no placeholder, so rows don't jump. Folder rows have
  no totals.
- **While counting** (T182, Elisa's choice of 7 Dec 2026, over a loader on each row): one
  12 px spinner after the file count in the Files heading (`.counting-lines`), after 300 ms,
  tooltip "Counting lines…", still with reduced motion, hidden from screen readers. A
  Refresh keeps the old numbers until the new ones replace them (`keptCounts`); before,
  every row emptied and filled again.

## In code (T191, where a branch split off)

Elisa's choices of 6 Dec 2026 (Notion T191). The texts of the line and A's label changed with
CD-474: see "A's label and History's rows" below.

- **The line under the History header**, `text-label`, one line: "Branched from
  [main ▾] · 3 only here" (the full "3 commits only on this branch" in its tooltip), or
  "Last synced with [main ▾]" once the base was merged into the branch. The base is a
  `Dropdown` without a border, showing its name; its first option, "Automatic", goes back to the
  base the backend picks, the others are the local and remote branches. A base picked by
  hand is kept across restarts per repository (its main worktree's path) and branch, in
  `cluediff.historyBases`; nothing is written to git. With a base that shares no commit:
  "Shares no commit with [x ▾]". The dropdown also stays while the base loads ("Finding
  the base…"), when none is found ("No base found") and next to an error, so another
  base or "Automatic" can always be chosen: "No base found · Choose ▾", "Base · Choose ▾ ·
  Couldn't find where this branch split off" (error colour, git's message in the tooltip).
- **Instead of that line**, in the text colour: "Merged into main: all its commits are
  there." or "Squash-merged into main: all its changes are there." (a branch at a trunk's
  tip is not "merged"). Nothing for `main` or `master` themselves. A branch that never had a
  commit isn't merged when `main` moves on: it keeps "Branched from main · no commits yet".
  When git doesn't record which of the two it is: "No commits that main doesn't have.",
  without the "merged" tag (CD-476, Elisa's choice of 25 Dec 2026). A base picked by hand
  takes the place of that note.
- **Rows** keep their 48 px. A commit only on the branch has a 3 px accent bar on its
  left edge (12 px from the top and bottom); the commit where it split off has a 1 px
  dashed accent line along its top (the divider) and "branched from main" (or "synced
  with main") in accent after its date. Both are pseudo-elements, so hover and
  selection still show; the row's tooltip says it too. The markers follow which commits
  git lists as only on the branch, not their place: in date order a base commit merged
  in can sit among them.
- **"merged" tag** (`Tag`) on merged branches in the A/B dropdowns and the History
  picker, and on a worktree whose branch is merged.

## In code (T210, git graph)

Elisa's choices of 7 Dec 2026 (Notion T210):

- **Where:** left of each History row's two lines, inside the row (`GraphCell`,
  `src/graph/GraphCell.tsx`): one SVG per row, 48 px tall, so the lines of two rows meet
  at the row's edge. Lanes are 12 px; the column is as wide as the widest row laid out so
  far, 1 to 6 lanes (12 to 72 px), then the row's usual 8 px gap.
- **Colours:** the branch shown (its first-parent line) in `--graph-0` = accent; the other
  lines take `--graph-1` to `--graph-4` in turn, a soft palette of the graph's own, used
  nowhere else: teal, violet, amber, rose (light `#167f86`, `#8352c4`, `#9a6200`,
  `#bf4677`; dark `#5fc4c4`, `#b39cf0`, `#d9a95c`, `#ee8db0`). No line takes the diff's
  green and red or the A/B colours. Each reaches 3 : 1 (4 : 1 or more in fact) on the
  panel, a hovered and a selected row, in both themes (`tokens.test.ts`). Elisa first
  tried accent and muted grey only, and chose this palette after seeing it.
- **Marks:** lines 2 px, round ends. A commit is a 4 px dot with a 1.5 px ring in the
  panel's colour; a merge (two parents or more, even where a shallow clone cut its lines)
  is a ring (3.5 px, 2 px stroke) in its line's colour. A line cut
  after 40 rows ends with a small arrowhead pointing down; the commit it led to has a short
  stub with an arrowhead pointing up, in the cut line's colour (gitk does the same). When a
  line also comes down into that dot, the stub sits beside it: on its right, or on its left
  in the column's last lane.
- **Classes only** (`.graph-line-0`, `.graph-dot-1.merge`, … in `App.css`), no inline
  styles: the content security policy allows them.
- **Screen readers:** the SVG is `aria-hidden`; the row's tooltip adds "Merge of 2
  parents" for a merge. T191's accent bar (only on this branch) and dashed fork line stay
  as they were, on the row's edge and top.

## In code (CD-474, A's label and History's rows)

Elisa's design of CD-473 (24 Dec 2026):

- **A's label**, when A is a fixed commit: name · role · short id, "main · start of this
  branch · 4c1d9e2". The name is in the text colour, the rest muted, the id in mono. Cut from
  the end at 48 characters; the tooltip then starts with the whole label. Above the diff and
  in "Back to …", no id. The roles: "start of this branch", "last synced", "last commit",
  "detached commit" (then the id comes first) and "start of these commits" (detached, with a
  base). The tooltip is one sentence, then "A stays at this commit as new commits are
  made." In code: `startOf` (`src/compare.ts`).
- **A branch without commits of its own** takes the name of the trunk it sits on (`main`,
  `master` or their remote copy: `trunkAt`), in A's label and in History's line: "Branched
  from main ▾ · no commits yet". With uncommitted changes the end is left out: their row says
  it. The backend gives no base for such a branch; the page finds the trunk in the branches it has
  listed.
- **Branch names on a row** (`namesByCommit`, no git call): first on the second line, an 18 px
  outlined box each; the shown branch filled with `--selected`, in accent, weight 600. Order:
  the shown branch, the one A names, other local ones, remote ones. Two at most, then "+N" with
  the tooltip "Also here: …". A local branch and its remote copy at the same commit are one name
  with an 11 px cloud. What doesn't fit goes whole: the author, the date, then the id (the line
  wraps, and only its first line shows).
- **Uncommitted changes:** the first row when the shown branch is checked out in a folder with
  changes: "3 files · not committed yet", the accent bar, a dashed ring (4.5 px), and a dashed
  line down to the last commit. The number is a comparison of the branch with the folder
  (`changeCount`, as in the worktree picker), from the same last commit as a click, so it is
  what a click lists. It is read only while History is on screen and never holds back the
  commit list. The folder is watched too, unless A and B are already two other folders (two is
  the most that is watched): then the row follows a Refresh, or a change in those. Never "0 files": no row
  then, and none until the number is known. When git fails: "Couldn't check for changes" in
  the error colour.
- **A click on that row:** A = the branch's last commit, B = the folder, with "Back to …" as
  for a commit. The arrow keys reach it like any row.
- **A and B badges** at the end of a row's first line, A before B. B is on "Uncommitted
  changes" when that row is there, else on the folder's last commit. A side on no listed row has
  no badge.
- **Screen readers** hear a row's title, "A is this commit", every branch name ("Branches here:
  fix/long-titles (shown), main, origin/main", cut or not), then the id, date and author. The
  drawn names, badges and graph are hidden from them.
- **Speed:** on `rust-lang/rust` (65,737 files, `--depth 100`, Apple M3, 25 Dec 2026, 6 runs
  each) History's first page took 556 to 657 ms without the count and 627 to 641 ms with it
  running next to it; the count came after 2.6 to 2.7 s.
- **Checked** by `scripts/check-history.mjs` (docs/testing.md): 15 cases, headless.

## In code (T330, Ask why)

First slice; the look is deliberately plain until the later slices (resize, pin;
drag came with CD-477).

- **The button**: selecting text in either side shows a small "Ask why" `Button`
  (26 px high, accent border, the floating shadow) under the last selected line, at the
  start of that side's text. It appears when the pointer is released, not while
  dragging, and scrolls with the lines. It covers the start of the next line; the
  selected lines stay clear. With Wrap lines on, it goes under the row of text the
  selection ends on, not under the whole wrapped line (CD-383): under a few words at
  the start of a long line it stays near them, and covers the start of that line's
  next row instead. A selection that takes the whole line (a triple click) keeps it
  under all of it. The card still goes under the whole line. One selection at a time
  (CD-382): a click in the other side's text (also on its unchanged-lines bar, which
  puts its cursor there) or a key there clears this side's selection and hides its
  button, without scrolling. Its tooltip names the lines ("Ask why about lines 12–18
  of B"). With a narrow side B it stays under the lines: it moves left only if it doesn't
  fit itself, not because the card wouldn't (CD-446).
- **The card** (`.ask-card`, `AskCard.tsx`) takes the button's place, or further left,
  over A, when it doesn't fit there: at most 520 px
  wide, `raised` background, 1 px `border`, `radius`, the floating shadow of
  "Elevation". It sits in the scrolling area, so it moves with the lines, below them
  (above them when it would reach past the end of the diff and fits above: near the
  end of a file it would otherwise add empty room under the last line), and stays
  open while the diff is scrolled or the selection changes. One card at a time.
  - **With a card open (CD-381):** a new selection still gets its own "Ask why"
    button (drawn over the card where the two meet); clicking it replaces the card
    and stops an ask still running. A click outside the card, anywhere in the
    window, closes it only when nothing would be lost: the question is still the
    suggested one and nothing was asked yet. A typed question, a running ask, an
    answer or an error keep it open until Esc or Close, because the user may be
    clicking around the code while reading it (`closesOnOutsideClick` in `ask.ts`).
    A press that only resizes or scrolls doesn't count: on a divider, on a scrollbar
    (except one drawn over the content, as macOS does by default), or a touch the
    browser takes over to scroll (`isOutsideClick` in `AskWhy.tsx`).
  - **Moving it (CD-477):** by its header, with the mouse, a pen or a finger (from 4 px on: a
    click moves nothing). A moved card stays where it was put in the window while the lines
    scroll behind it, always all inside the visible part of the diff, 8 px from its edges, also
    after a resize or when an answer makes it taller (`keepInView` in `ask.ts`). Taller than
    the diff, it scrolls inside, under its header. Double-clicking the header, or Enter on the
    grip, puts it back by its lines and scrolls there. Each new card opens by its own lines.
    It is `position: fixed` in the same element (`movedStyle` in `AskWhy.tsx`): moving the card
    to another parent would lose the focus and the drag. So no parent of the diff may have a
    `transform`, `filter` or `container-type`: the card would be placed from that parent.
  - Header: a grip (Lucide "grip-vertical", `muted`), "Ask why" (600), a "Preview" tag (`text-label`, `muted`, 1 px `border`,
    `radius-small`; its title says how it works may change), "Example"
    in the same tag in `accent` for the online demo's answers, the lines in `muted`
    ("lines 12–18 of B"), a close icon button (Lucide "x").
  - Question: a two-row text field with "Why was this changed?" selected, so typing
    replaces it. Enter asks, Shift+Enter starts a new line. Under it, in `text-label`
    and `muted`, what will be sent and where (B's commit message only when B is a
    commit; a whole pull request's title and description instead) and to which agent, then "A preview: how it works may change in later
    versions."; a problem (too many lines, no question) in `error`, with the primary
    button "Ask Claude Code" (or "Ask Codex") disabled. With both agents installed, a
    segmented switch "Claude Code | Codex" sits at the left of the button (CD-403); with
    none, the card says in `error` what to install, and the button reads "Ask", disabled.
  - Waiting: the question in 600, "Asking Claude Code…" (or "Asking Codex…"), and
    "Stop", which goes back to the question.
  - Answer: text with its line breaks (`pre-wrap`), at most 320 px high, then
    scrolling. Four marks are shown as formatting, everything else as typed: `code`
    in `mono` at 12.5 px, bold in 600, italic, and a code block in `text-code` on `bg`
    with a 1 px `border` and `radius-small`, which scrolls sideways instead of
    wrapping. Paragraphs and code blocks are `space-8` apart. Under the answer, in
    `text-label` and `muted`: "Claude Code (Sonnet) worked this out from the diff. It
    didn't write the change and doesn't remember it, so treat it as a likely reason, not a
    fact." (For Codex: "Codex worked this out…".) "Ask again" goes back to the question. An error shows in `error` with "Back to the question".
- **The asked lines** keep a 3 px accent line at their left edge while the card is open
  (`.wl-askedLine`, an inset shadow, so the diff's tints and the `+`/`−` markers stay):
  the selection's own highlight fades when the focus moves to the card. More than 400
  lines get no marks: the card only says they are too many.
- **Keyboard and screen readers**: the card is a `dialog` that doesn't block the page,
  named "Ask why: lines 12–18 of B". Opening it moves the focus to the question; while
  it waits or shows the answer, the focus is on the card itself (no ring around the
  whole card; its controls show their own), and the wait and the answer are an
  `aria-live` region. An answer that arrives while the focus is elsewhere (back in the
  diff) leaves it there: the live region announces it. Esc closes it from the card or the diff and returns the focus to
  the side it was about.
  The grip is a button, the first in the card: with the focus on it, the arrow keys move the
  card by 16 px, with Shift by 64 px, and Enter puts it back.

## In code (T265, lines first)

- **The diff compares lines first, then characters** (`src/lineDiff.ts`, given to
  CodeMirror as `diffConfig.override`). CodeMirror's own diff works on characters and,
  past 500 changed characters (`scanLimit`), falls back to a rough diff: a README with
  14 separate changes showed as one block from the first to the last. Raising the limit
  to 5,000 found them but took 273 ms for that file and would still break on larger ones.
- **How:** the lines both files share at the start and the end are left out; each other
  line becomes a number (the same text, the same number). On those numbers:
  1. **Myers** (as `git diff`, the smallest diff), our own, with a budget of 500,000 steps
     (about 5 ms), also inside one long run of equal lines: CodeMirror's `diff` on lines
     had no limit we could control (Codex review round 2 of PR #60: 3 s on 120,000
     repeated rows).
  2. When Myers needs more (time grows with a range's length times its changes: 577 ms
     for a 50,000-line file with 500 scattered edits), the range is **split at the lines
     found exactly once on each side** (the "patience" step of `git diff --patience`), and
     each piece tries Myers again. Only with at least one such line for 64 lines of the
     range: otherwise a unique line moved among 1,100 `return null;` showed them all as
     deleted and added again.
  3. All runs and searches share a budget (2 million steps plus 16 a line) and a 500 ms
     deadline; what is left past them is **one block**, as the old diff showed.

  When a few lines moved past as many others (a statement and a `}` swapped), both readings
  cost the same and Myers may keep the `}` unchanged; the longer side is kept instead, so
  only the `}` shows as moved (Codex review round 3).

  Inside each changed group, CodeMirror's character diff marks the changed words with its
  old limits (500, and 2 s shared by the file). Its `halfMatch` runs before its time check
  and takes time in proportion to the square of a group's length on similar, repetitive
  text (12 ms at 10,000 characters, 41 ms at 20,000; two groups of 99,000 froze the window
  for 1.8 s in round 3). So groups over 20,000 characters on either side, and groups past
  a file budget (the sum of each group's longer side, squared, up to 20,000²), get no
  changed words: at most about 50 ms in all.
- **Word marks:** a chunk changed as a whole (one change over all its text, e.g. a rough or
  too large block, or `a` → `b`) gets no word marks, only the line tint, as added-only and
  deleted-only chunks already did (`changedWordRanges` in `src/compare.ts`). CodeMirror
  joins changes less than 3 characters apart, so a too-large, added or deleted line, a blank
  line and a one-word edit can become one change. The diff therefore also says which groups it didn't
  compare by character, and the words of the others (`GroupMarks` in `src/lineDiff.ts`): in
  such a joined change only those words are marked (T268).
- **Blank lines:** CodeMirror's chunks start on the next line when a change starts at a
  line end on both sides, so a blank line added or deleted next to blank lines can lose a
  line on screen. Each added or deleted group of lines is checked the way CodeMirror makes
  chunks (`fromLine`, `toLine`) and, if any of its lines wouldn't show, moved back one
  character at a time while the text stays the same. Over every pair of files of up to 5
  lines of `""`, `a` or `b` (528,529 pairs), no changed line is hidden and no chunk is
  empty; CodeMirror's own diff gets 5,382 of them wrong. Changes empty on both sides are
  dropped.
- **Measured in Node** (8 Dec 2026, median of 5), against the old diff: the README 14
  chunks in 3–6 ms (was 1 chunk); `Cargo.lock` 19 chunks in 1.5 ms and
  `package-lock.json` 16 in 2 ms (each was 1); 50,000 lines with 500 edits 500 chunks in
  31–38 ms; two different 1 MB single lines 1 chunk in 0.1 ms (13 ms before); 120,000
  repeated rows between different first and last lines 16 ms; two 5 MiB files of blank
  lines with different first lines 15 ms and 9 MiB of memory (327 MiB before the shared
  ends were left out).
- **Still rough:** a range with too many changes for Myers' budget and too few unique
  lines to split, e.g. 30,000 identical lines with scattered edits (1 block, 7 ms); past
  a million lines between the shared ends, one block.

## In code (T170, repo tabs)

- **A row of tabs above the comparison bar** (Elisa's choice, 10 Dec 2026), not in it as
  the Project brief's Layout first drew: a row has room for many tabs, and each tab keeps
  its own comparison bar. 40 px, the `panel` background, one tab per open repository named
  after its folder (the full path and the tab's shortcut in the tooltip), then **Open
  repository…** and, in the demo, "demo data". The tab shown has the app's tab look: text
  colour, 600 weight and a 2 px `accent` underline; the others are `muted`. Too many tabs
  scroll sideways (no scrollbar drawn); a name past 28 characters is cut with "…".
- **Tab focus** uses 8 px of padding on each side of the name to centre it in
  the focus ring while keeping the same total width.
- **Close button** stays visible on every tab. The 20 px button has a 12 px
  `muted` × after the name. On hover it uses `text` on a `selected` background.
- **Keyboard:** the row is a WAI-ARIA tab list with one Tab stop: Left/Right (wrapping),
  Home and End move and show a tab at once; Delete or Backspace closes the focused tab and
  the focus goes to the tab shown next. The close buttons have no Tab stop, so the list
  holds only tabs (each tab's wrapper is `role="presentation"`). Anywhere in the window:
  Ctrl+Tab and Ctrl+Shift+Tab; ⌘1 to ⌘8, ⌘9 the last tab, ⌘⇧] and ⌘⇧[ (Ctrl+1 to Ctrl+9
  on Windows and Linux), read from the key's place (`code`), so other keyboard layouts
  work too. After a key, the focus goes to the tab shown: what had it may be hidden with
  the tab before. ⌘W (Ctrl+W) closes the tab shown, and the window once no tab is left;
  ⌘R (Ctrl+R) refreshes the tab shown like Refresh; desktop app only, the browser demo
  keeps both keys. The app's menu is Tauri's default with Close Window moved to ⌘⇧W
  (`src-tauri/src/menu.rs`), so ⌘W reaches the page. Elisa's choice after the visual
  test on 10 Dec, replacing "no ⌘W".
- **Each tab keeps its own state** (`RepoView` in `src/App.tsx`): a tab not shown stays in
  the page, hidden, with its A and B, file, folders, History and scroll. A tab of the last
  run is put in the page only when first shown, so a start with many tabs compares only
  one repository. Wrap lines, the left panel's width and the History split are the same
  in every tab.
- **Closing:** the tab after the closed one is shown, else the one before (as browsers
  do); the last one closed brings back the start screen.
- **The demo** opens the agent's worktree from the welcome screen or **+**.
  **Review a worktree…** can also open main. Each folder reuses its own tab.
- **Review a worktree…** (CD-451) opens a modal from File or B → Worktrees.
  Even with one folder, wait for a click or Enter so the user can inspect A and B
  or cancel. Keep the dialog heading in place and reserve space for two rows
  while Git lists folders. Show the spinner after 300 ms to avoid a flash.
  Keep the comparison bar's reading order in each preview. Under the branch
  or detached commit, show A (starting commit), B (working folder), then the
  count for the whole comparison. Use the primary text colour for B so the
  folder being chosen stands out. Keep A and the file count muted.
  A's label is the same here and on the toolbar: branch, role and ID (CD-474).
  The tooltip explains why ClueDiff chose that commit and that A stays fixed
  as the branch moves. In B, separate “Review a worktree…” (sets both sides)
  from the individual folders under “Worktrees (change B only)”.
  The border and label mark the current folder. Mouse movement and arrow keys
  share one highlight so a stationary pointer cannot highlight a second row.
  Preview counts run one at a time and discard their snapshots. Keeping them would
  evict previews the user still needs after Escape. Closing the picker stops new counts.
  One count already in progress can finish in the background, up to the comparison
  deadline of 60 seconds. It may read the same files as the newly opened tab.
  On selection, the normal external open flow computes A again because the branch
  may have moved. Once a choice starts saving, outside opens wait for it so every
  saved tab appears and the latest request determines which one is shown.
  Both a choice and an outside open that dismisses the picker move focus to
  the selected tab after the dialog closes. Otherwise Delete could close the
  old tab. Escape leaves focus on the opener.
  **Current folder** keeps the source tab's path, including a subfolder or a
  symbolic link. Other rows use the path Git lists. Tabs match by path, so a
  worktree already open under a different path can get a second tab.
  Ordinary B choices still leave A alone.

## The PR tab's design (CD-436)

Elisa's choices of 15 Dec 2026, made on a clickable mockup ("ClueDiff · PR tab mockup", a
private Claude artifact, shared on request). What the second part of T320 builds; what is
already in code has its own "In code" section.

- **One at a time:** the left panel holds the list, or the pull request opened from it, never
  both. Compared with the Project brief's split (list on top, files below), which left about
  half the rows for files: 7 against 14 in a window 832 px tall.
- **The list:** a switch **Open | Closed** (`Segmented`) under the header. Open is the default
  and includes drafts (tag "draft"). Closed holds the merged ones and those closed without
  merging (tags "merged" and "closed"), the 30 updated last, with a line saying that the others are
  on GitHub; GitHub is asked for them only when Closed is chosen. No open ones: "No open pull
  requests.", and that the others are under Closed. A closed one opens like an open one.
- **Opening one:** a click, or Enter or Right on its row. Up and Down only move through the
  list, with each one's overview on the right. Opened, the panel has, from the top: "Pull
  requests" (Lucide "undo-2", back to the list) and "Open in GitHub"; the title, at most two
  lines, and the number; an **Overview** row; the commits; the Files header and the tree.
  "Open in GitHub" is only here, not in the overview too.
- **The right side follows the left.** Overview selected: the description. A file selected: its
  diff. Going back to the list (the button, or Esc in the panel) shows the overview of the pull
  request picked there, and the whole of it in the bar: never a file or a commit that is no
  longer selected anywhere (Elisa, 15 Dec 2026).
- **Commits:** a `Dropdown` above the files, "All 4 commits" first and chosen at the start, then
  each commit, oldest first (the order they are read in), with its short id and date. Next to
  it, two 26 px buttons for the previous and the next commit; before the first one comes "All
  commits". Choosing one shows its files and the first file's diff, or the same file's when the
  commit changes it too. Under the menu, only for a single commit: "2 of 4 · 5b8005c · 1 day
  ago" and **All commits**, the one click back to the whole pull request. With a single commit
  in the pull request: no menu, only "1 commit", its id and date.
- **A commit that merges the base in** is compared with its first parent, as in History, with a
  line saying that its changes come from the base ("Brings main into the branch: these changes
  come from main.").
- **The bar:** the tab has an A and B of its own, shown as labels, not menus: badge, icon, name
  and short id, without a control's background and border. Whole pull request: A is the base
  branch at the commit where it split off, B its branch at the newest commit. One commit: A is
  the commit before it, B the commit. Files and History keep their A and B, untouched, so no
  "Back to …" button is needed. The brief had the click change the shared A and B; but the
  pull request's commits are in ClueDiff's private copy, not in the repository, so the menus
  couldn't offer them. Nothing picked: "Pick a pull request to see what it changes."
- **No "Changed | All" and no "Ignored"** here: neither side is a worktree, so Ignored never
  applies; All can come later. Until then a pull request's unchanged files can't be opened.
- **The overview in a wide window:** from 860 px, two columns: the description (at most 80
  characters a line) and, beside it, the list of commits, a click on one opening it. Narrower:
  one column, the commits below the description.
- **Ask why** works on both kinds of diff. On one commit it sends that commit's message, as
  today. On the whole pull request it sends its title and description instead: the newest
  commit's message would explain only a part. The card says so: "Sends your question, these
  lines, the file, its path, its diff and the pull request's title and description to …".
  It is a stranger's text, like the diff.
- **While the commits download:** the overview can be read at once; in the panel, under the
  Overview row, "Downloading the commits…" with the small spinner. Failed: the reason and "Try
  again" in the same place.
- **New commits** found by a Refresh never change the diff being read: a line above it says
  "This pull request has new commits." with "Show it", like the "Reload" line. (First "1 new
  commit": without the number since 16 Dec 2026, Elisa's choice, see "In code".)

## Not decided here

- Navigation beyond the comparison screen: R0.4.
- Finer visual polish: T140.
- A manual light/dark switch.
