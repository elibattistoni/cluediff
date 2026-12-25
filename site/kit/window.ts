/*
 * A small working copy of ClueDiff's window for the product page and the
 * guide (docs/site.md, "The working copy of the app"): Files, History, pull
 * requests and Ask why, on a made-up project (project.ts). It imitates the
 * app: it runs none of its code, reads no repository and sends nothing.
 *
 * The HTML is built as text. Only `escape`d text goes in it, and never a
 * `style="…"`: the pages' policy refuses one (site/vite.config.ts), while
 * setting a style from here is allowed.
 */
import { githubMark, icon, type IconName } from "./icons";
import {
  BASE,
  type Example,
  FILES,
  FILES_SAVED_AGAIN,
  GITHUB,
  HISTORY,
  type Kind,
  PULLS,
  type Row,
  type SampleFile,
  type SamplePull,
  type SideName,
  STORY,
  WORKTREE,
} from "./project";
import { code, escape, paragraphs, plain } from "./text";

export type Agent = "claude" | "codex";
export type View = "files" | "history" | "pulls";

/** What the window shows. Files are named by their path in the project. */
export interface WindowState {
  view: View;
  /** The open file in Files and History. */
  file: string;
  /** The commit picked in History, by its short id, or `UNCOMMITTED`. */
  commit: string | null;
  /** A is where the branch split off, as when an agent opened the folder; otherwise A is the branch. */
  split: boolean;
  pullList: "open" | "closed";
  /** The opened pull request, its open file (`null`: the Overview) and its picked commit (`null`: all). */
  pull: number | null;
  pullFile: string | null;
  pullCommit: string | null;
  agent: Agent;
  wrap: boolean;
  /** Side A's share of the diff's width, in percent. */
  share: number;
}

const START: WindowState = {
  view: "files",
  file: STORY.file,
  commit: null,
  split: false,
  pullList: "open",
  pull: null,
  pullFile: null,
  pullCommit: null,
  agent: "claude",
  wrap: false,
  share: 50,
};

export type WindowEvent =
  | "view"
  | "file"
  | "commit"
  | "pull"
  | "refresh"
  | "reload"
  | "select"
  | "open"
  | "ask"
  | "answer"
  | "copy"
  | "close";

/** The parts of the window the guide can point at (`point`). */
export type WindowPart =
  | "tabs"
  | "bar"
  | "wrap"
  | "refresh"
  | "rail"
  | "panel"
  | "shown"
  | "history"
  | "split"
  | "back"
  | "commits"
  | "note"
  | "diff"
  | "fold"
  | "card";

export interface WindowOptions {
  /** What a screen reader calls the window. */
  label?: string;
  /** The repositories in the tabs; the first one is open. */
  tabs?: readonly string[];
  start?: Partial<WindowState>;
  /** Something the visitor, or a method below, did. */
  onEvent?: (event: WindowEvent) => void;
}

export interface AppWindow {
  /**
   * Shows something else, as it was before `agentSaves`, with its lines folded and its folders open.
   * Closes the card and clears the selection.
   */
  show(state: Partial<WindowState>): void;
  /** Selects lines of the open file, as dragging over them does. */
  select(lines: { side: SideName; from: number; to: number }): void;
  /** Opens the card on the selected lines: at the question, at the answer, or just after Copy for agent. */
  card(step: "question" | "answer" | "copied"): void;
  /** Asks about the selected lines: the wait, then the answer. */
  ask(): void;
  /**
   * The agent saves again: a new file in the list, and the open file's
   * "changed" line. Once: later calls change nothing, until `show`.
   */
  agentSaves(): void;
  /** Draws an outline around a part, or takes it away. */
  point(part: WindowPart | null): void;
}

interface Selection {
  side: SideName;
  from: number;
  to: number;
}

interface Card {
  step: "question" | "asking" | "answer";
  question: string;
  answer: string;
  copy: keyof typeof COPY_RESULT;
}

const QUESTION = "Why was this changed?";
const NOT_PREPARED =
  "This is an example on a web page, so no agent reads these lines. In the app, your own Claude Code or " +
  "Codex answers here, from this file and its diff. Lines with a blue dot have an example answer.";
/** On the card from the start, so nobody takes the example for a real ask. */
const EXAMPLE = "An example: nothing is sent from this page.";
const COPY_RESULT = {
  none: "",
  copied: "Copied: paste it into your agent.",
  failed: "Your browser didn't let this page copy.",
} as const;
/** How long the made-up agent takes, in ms. */
const ANSWER_MS = 1300;
/** Unchanged lines kept around a change, and the fewest worth folding: the app's (src/DiffView.tsx). */
const FOLD_MARGIN = 3;
const FOLD_MIN = 6;

const AGENTS: Record<Agent, { name: string; model: string }> = {
  claude: { name: "Claude Code", model: "Sonnet" },
  codex: { name: "Codex", model: "GPT-6.2-Sol" },
};

const KIND_ICON: Record<Kind, IconName> = { added: "plus", deleted: "minus", modified: "dot" };

const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const last = <T>(list: readonly T[]): T => list[list.length - 1];

/* ---------- Pieces also used by the agents' windows (agents.ts) ---------- */

export const badge = (side: "A" | "B") => `<span class="kit-badge kit-${side.toLowerCase()}">${side}</span>`;

export const kindBadge = (kind: Kind) =>
  `<span class="kit-kind kit-kind-${kind}" title="${kind}">${icon(KIND_ICON[kind], 12)}<span class="kit-hidden">${kind}</span></span>`;

export const counts = (file: SampleFile) =>
  `<span class="kit-counts"><span class="kit-plus">+${file.added}</span> <span class="kit-minus">−${file.removed}</span></span>`;

/** The value of History's first row, in place of a commit's id. */
const UNCOMMITTED = "uncommitted";

/**
 * What an ask sends, as the app's card says it (`sentNote` in src/ask.ts,
 * with the question and the path as CD-420 words it): never less than that.
 */
export function sentNote(about: "worktree" | "commit" | "pull", agent: Agent): string {
  const { name, model } = AGENTS[agent];
  const more = {
    worktree: "its path and its diff",
    commit: "its path, its diff and B's commit message",
    pull: "its path, its diff and the pull request's title and description",
  }[about];
  return `Sends your question, these lines, the file, ${more} to ${name} (${model}), on your account, only when you ask.`;
}

/* ---------- The diff's rows, with their line numbers and folds ---------- */

interface Line extends Row {
  /** Line numbers, `null` on the empty side. */
  na: number | null;
  nb: number | null;
}

type Block = { lines: Line[] } | { folded: Line[]; key: string };

/** The rows with their numbers, long unchanged runs apart: 3 lines stay next to a change. */
export function blocks(file: SampleFile): Block[] {
  let na = 0;
  let nb = 0;
  const lines = file.rows.map((row) => ({
    ...row,
    na: row.a === null ? null : ++na,
    nb: row.b === null ? null : ++nb,
  }));
  const out: Block[] = [];
  for (let at = 0; at < lines.length; ) {
    let end = at;
    while (end < lines.length && lines[end].changed === lines[at].changed) end++;
    const from = at === 0 ? at : at + FOLD_MARGIN;
    const to = end === lines.length ? end : end - FOLD_MARGIN;
    if (!lines[at].changed && to - from >= FOLD_MIN) {
      out.push({ lines: lines.slice(at, from) });
      out.push({ folded: lines.slice(from, to), key: `${file.path}:${from}` });
      out.push({ lines: lines.slice(to, end) });
    } else {
      out.push({ lines: lines.slice(at, end) });
    }
    at = end;
  }
  return out.filter((block) => "folded" in block || block.lines.length > 0);
}

/* ---------- The window ---------- */

export function mountWindow(host: HTMLElement, options: WindowOptions = {}): AppWindow {
  const tabs = options.tabs ?? ["notes-app", "website"];
  const state: WindowState = { ...START, ...options.start };
  const emit = (event: WindowEvent) => options.onEvent?.(event);

  let selection: Selection | null = null;
  let card: Card | null = null;
  let answering: ReturnType<typeof setTimeout> | undefined;
  let pointed: WindowPart | null = null;
  const closedFolders = new Set<string>();
  const openedFolds = new Set<string>();
  /** The agent saved again (`agentSaves`). */
  let saved = false;
  /** The open file is still shown as it was before that. */
  let held = false;
  /** The diff on screen: its scroll is kept while it stays the same. */
  let shownDiff = "";
  /** The pull request highlighted in the list, whose overview is shown; `null`: the first. */
  let looked: number | null = state.pull;
  /** Lines are being selected, from this one. */
  let drag: { side: SideName; from: number } | null = null;

  host.classList.add("kit");
  host.innerHTML = `<div class="kit-window" role="group" aria-label="${escape(
    options.label ?? "ClueDiff, a working example with made-up code",
  )}"><div class="kit-tabs" data-part="tabs"></div><div class="kit-bar" data-part="bar"></div><div class="kit-body"><div class="kit-rail" data-part="rail"></div><div class="kit-panel" data-part="panel"></div><div class="kit-main"></div></div></div><p class="kit-hidden" role="status"></p>`;
  const find = <T extends HTMLElement = HTMLElement>(selector: string) => host.querySelector<T>(selector);
  const part = (name: WindowPart) => find(`[data-part="${name}"]`);
  const area = (name: string) => find(`.kit-${name}`) as HTMLElement;
  /** Tells a screen reader what changed. In one place that stays, as a new one isn't read out. */
  const say = (text: string) => {
    (find('[role="status"]') as HTMLElement).textContent = text;
  };

  /* What is shown */

  const pull = (): SamplePull | undefined =>
    state.view === "pulls" ? PULLS.find((p) => p.number === state.pull) : undefined;
  const pullCommit = () => pull()?.commits.find((c) => c.id === state.pullCommit);
  const commit = () => (state.view === "history" ? HISTORY.find((c) => c.id === state.commit) : undefined);
  /** The files of the worktree that aren't in a commit yet: History's first row. */
  const uncommitted = () =>
    (saved ? FILES_SAVED_AGAIN : FILES).filter((f) => !HISTORY.some((c) => c.own && c.files.includes(f)));
  const onUncommitted = () => state.view === "history" && state.commit === UNCOMMITTED;
  /** The agent's worktree is on screen, not a commit or a pull request. */
  const onWorktree = () => state.view !== "pulls" && !commit() && !onUncommitted();

  function files(): readonly SampleFile[] {
    if (state.view === "pulls") return pullCommit()?.files ?? pull()?.files ?? [];
    const picked = commit();
    if (picked) return picked.files;
    if (onUncommitted()) return uncommitted();
    if (!saved) return FILES;
    // The list is up to date; the open file waits for Reload.
    return FILES_SAVED_AGAIN.map((f) => (held && f.path === state.file ? (FILES.find((o) => o.path === f.path) ?? f) : f));
  }

  function openFile(): SampleFile | undefined {
    const path = state.view === "pulls" ? state.pullFile : state.file;
    const list = files();
    return list.find((f) => f.path === path) ?? (state.view === "pulls" ? undefined : list[0]);
  }

  /** The two sides as the bar names them, or `null` when no pull request is open. */
  function sides(): { icon: IconName; name: string; role?: string; id?: string; tooltip?: string }[] | null {
    const p = pull();
    if (state.view === "pulls") {
      if (!p) return null;
      const one = pullCommit();
      if (!one) {
        return [
          { icon: "branch", name: BASE.branch, id: BASE.id },
          { icon: "branch", name: p.head, id: last(p.commits).id },
        ];
      }
      return [
        { icon: "commit", name: p.commits[p.commits.indexOf(one) - 1]?.id ?? BASE.id },
        { icon: "commit", name: one.id },
      ];
    }
    const picked = commit();
    if (picked) {
      return [
        { icon: "commit", name: picked.parent },
        { icon: "commit", name: picked.id },
      ];
    }
    // Named as in the app (`startOf` and `lastCommitOf` in src/compare.ts).
    const stays = "A stays at this commit as new commits are made.";
    return [
      onUncommitted()
        ? {
            icon: "commit",
            name: WORKTREE.branch,
            role: `last commit · ${HISTORY[0].id}`,
            tooltip: `The last commit of ${WORKTREE.branch} when this review started. ${stays}`,
          }
        : state.split
          ? {
              icon: "commit",
              name: BASE.branch,
              role: `start of this branch · ${BASE.id}`,
              tooltip: `Where ${WORKTREE.branch} starts: the newest commit of ${BASE.branch} it has. ${stays}`,
            }
          : { icon: "branch", name: BASE.branch },
      { icon: "worktree", name: `${WORKTREE.branch} · ${WORKTREE.folder}` },
    ];
  }

  /* The bars */

  function drawTabs() {
    area("tabs").innerHTML =
      '<span class="kit-lights" aria-hidden="true"><i></i><i></i><i></i></span>' +
      tabs
        .map((tab, i) => `<span class="kit-tab${i === 0 ? " is-on" : ""}">${icon("folder", 14)}${escape(tab)}</span>`)
        .join("") +
      `<span class="kit-tab" aria-hidden="true">${icon("plus", 14)}</span>`;
  }

  function drawBar() {
    const pair = sides();
    area("bar").classList.toggle("is-split", state.split && onWorktree());
    if (!pair) {
      area("bar").innerHTML = '<span class="kit-muted">Pick a pull request to see what it changes.</span>';
      return;
    }
    // Labels, not menus, in a pull request (docs/design.md, "The PR tab's design").
    const label = state.view === "pulls";
    const [a, b] = pair.map(
      (side, i) =>
        `<span class="kit-side${label ? " is-label" : ""}"${side.tooltip ? ` title="${escape(side.tooltip)}"` : ""}>${badge(i === 0 ? "A" : "B")}${icon(side.icon, 14)}<span class="kit-cut">${escape(side.name)}${side.role ? `<span class="kit-muted"> · ${escape(side.role)}</span>` : ""}</span>${side.id ? `<span class="kit-id">${side.id}</span>` : ""}${label ? "" : icon("chevron", 14)}</span>`,
    );
    area("bar").innerHTML =
      `${a}${icon("arrow", 14)}${b}<span class="kit-space"></span>` +
      `<button type="button" class="kit-quiet kit-wide-only" data-do="wrap" data-part="wrap" aria-pressed="${state.wrap}">${icon("wrap", 15)}Wrap lines</button>` +
      `<button type="button" class="kit-quiet" data-do="refresh" data-part="refresh" aria-label="Refresh">${icon("refresh", 15)}</button>`;
  }

  function drawRail() {
    const views: [View, IconName, string][] = [
      ["files", "files", "Files"],
      ["history", "history", "History"],
      ["pulls", "pull", "Pull requests"],
    ];
    area("rail").innerHTML = views
      .map(
        ([view, shape, name]) =>
          `<button type="button" data-do="view" data-value="${view}" title="${name}" aria-label="${name}" aria-pressed="${state.view === view}">${icon(shape, 18)}</button>`,
      )
      .join("");
  }

  /* The panel */

  function tree(): string {
    const folders = new Map<string, SampleFile[]>();
    for (const f of files()) {
      const folder = f.path.includes("/") ? f.path.slice(0, f.path.lastIndexOf("/")) : "";
      folders.set(folder, [...(folders.get(folder) ?? []), f]);
    }
    const open = openFile();
    const names = [...folders.keys()].sort((x, y) => (x === "" ? 1 : y === "" ? -1 : x < y ? -1 : 1));
    return names
      .map((folder) => {
        const inside = folders.get(folder) ?? [];
        const closed = closedFolders.has(folder);
        const head = folder
          ? `<button type="button" class="kit-row kit-folder" data-row data-do="folder" data-value="${folder}" aria-expanded="${!closed}">${icon("chevron", 13)}${icon("folder", 14)}<span class="kit-cut">${folder}</span><span class="kit-pill">${inside.length}</span></button>`
          : "";
        if (closed) return head;
        const rows = inside.map((f) => {
          const on = f === open;
          const fresh = saved && onWorktree() && !FILES.some((old) => old.path === f.path);
          return `<button type="button" class="kit-row kit-file${folder ? " is-inside" : ""}${on ? " is-on" : ""}${fresh ? " is-new" : ""}" data-row data-do="file" data-value="${f.path}"${on ? ' aria-current="true"' : ""}>${kindBadge(f.kind)}<span class="kit-cut">${last(f.path.split("/"))}</span>${counts(f)}</button>`;
        });
        return head + rows.join("");
      })
      .join("");
  }

  const head = (title: string, count?: number) =>
    `<div class="kit-head">${title}${count === undefined ? "" : `<span class="kit-pill">${count}</span>`}</div>`;

  function historyPanel(): string {
    const own = HISTORY.filter((c) => c.own).length;
    const left = uncommitted().length;
    // The rows A and B are on, as in the app.
    const picked = commit();
    const a = onUncommitted() ? HISTORY[0].id : (picked?.parent ?? BASE.id);
    const b = picked?.id ?? UNCOMMITTED;
    const badges = (id: string) => `${id === a ? badge("A") : ""}${id === b ? badge("B") : ""}`;
    const on = (id: string) => (state.commit === id ? ' aria-current="true"' : "");
    const names: Record<string, string> = {
      [HISTORY[0].id]: `<span class="kit-branch is-shown">${WORKTREE.branch}</span>`,
      [BASE.id]: `<span class="kit-branch">${BASE.branch}</span>`,
    };
    const pending =
      `<button type="button" class="kit-commit is-own${state.commit === UNCOMMITTED ? " is-on" : ""}" data-row data-do="commit" data-value="${UNCOMMITTED}"${on(UNCOMMITTED)}>` +
      '<svg class="kit-graph" width="34" height="48" aria-hidden="true"><path class="kit-dashed" d="M17 30V48"/><circle class="kit-ring" cx="17" cy="24" r="4.5"/></svg>' +
      `<span class="kit-two"><span class="kit-commit-title"><span class="kit-cut">Uncommitted changes</span>${badges(UNCOMMITTED)}</span><small class="kit-cut">${left} files · not committed yet</small></span></button>`;
    const rows = HISTORY.map((c, i) => {
      const graph =
        `<svg class="kit-graph" width="34" height="48" aria-hidden="true">${i === 0 ? '<path class="kit-dashed" d="M17 0V19"/>' : ""}<path class="kit-lane" d="M17 ${i === 0 ? 24 : 0}V48"/>` +
        `${c.merge ? '<path class="kit-lane-2" d="M17 24C28 26 28 36 28 48"/>' : ""}<circle class="kit-node" cx="17" cy="24" r="5"/></svg>`;
      return `<button type="button" class="kit-commit${c.own ? " is-own" : ""}${c.merge ? " is-merge" : ""}${c.split ? " is-split" : ""}${state.commit === c.id ? " is-on" : ""}" data-row data-do="commit" data-value="${c.id}"${c.split ? ' data-part="split"' : ""}${on(c.id)}>${graph}<span class="kit-two"><span class="kit-commit-title"><span class="kit-cut">${escape(c.title)}</span>${badges(c.id)}</span><small class="kit-cut">${names[c.id] ? `${names[c.id]} ${c.id} · ${c.age}` : `${c.id} · ${escape(c.author)} · ${c.age}`}</small></span></button>`;
    });
    const back = state.commit
      ? `<div class="kit-back"><button type="button" class="kit-button" data-do="back" data-part="back">${icon("back", 14)}Back to ${BASE.branch}${state.split ? " · start of this branch" : ""} → ${WORKTREE.branch}</button></div>${head("Files", files().length)}${tree()}`
      : "";
    return `${head("History")}<p class="kit-info">Branched from ${BASE.branch} · ${own} only here</p><div data-part="history">${pending}${rows.join("")}</div>${back}`;
  }

  const stateTag = (p: SamplePull) => (p.state === "open" ? "" : `<span class="kit-tag">${p.state}</span>`);
  const choice = (action: string, value: string, label: string, on: boolean) =>
    `<button type="button" data-do="${action}" data-value="${value}" aria-pressed="${on}">${label}</button>`;

  const pullList = () =>
    PULLS.filter((p) => (p.state === "open" || p.state === "draft") === (state.pullList === "open"));
  const lookedAt = () => pullList().find((p) => p.number === looked) ?? pullList()[0];

  function pullListPanel(): string {
    const list = pullList();
    return (
      head("Pull requests", list.length) +
      `<div class="kit-controls"><span class="kit-switch" role="group" aria-label="Pull requests shown">${choice("pullList", "open", "Open", state.pullList === "open")}${choice("pullList", "closed", "Closed", state.pullList === "closed")}</span></div>` +
      `<p class="kit-info">${GITHUB} on GitHub</p>` +
      list
        .map(
          (p) =>
            `<button type="button" class="kit-pull" data-row data-do="pull" data-value="${p.number}"${p === lookedAt() ? ' aria-current="true"' : ""}><span class="kit-two"><span class="kit-cut">${escape(p.title)}</span><small class="kit-cut">#${p.number} · ${p.author} · ${p.age}</small></span>${stateTag(p)}</button>`,
        )
        .join("")
    );
  }

  function openedPullPanel(p: SamplePull): string {
    const picked = pullCommit();
    const at = picked ? p.commits.indexOf(picked) : -1;
    const step = (to: "before" | "after", name: string, off: boolean) =>
      `<button type="button" class="kit-step is-${to}" data-do="pullStep" data-value="${to}" aria-label="${name}"${off ? " disabled" : ""}>${icon("chevron", 14)}</button>`;
    const commits =
      p.commits.length === 1
        ? `<p class="kit-info" data-part="commits">1 commit · ${p.commits[0].id} · ${p.commits[0].age}</p>`
        : `<div class="kit-commits" data-part="commits"><select data-change="pullCommit" aria-label="Commits"><option value="">All ${p.commits.length} commits</option>${p.commits
            .map((c) => `<option value="${c.id}"${c === picked ? " selected" : ""}>${escape(c.title)} · ${c.id}</option>`)
            .join("")}</select>${step("before", at === 0 ? "All commits" : "Previous commit", at < 0)}${step("after", "Next commit", at === p.commits.length - 1)}</div>` +
          (picked
            ? `<p class="kit-info kit-place">${at + 1} of ${p.commits.length} · ${picked.id} · ${picked.age}<button type="button" class="kit-link" data-do="pullStep" data-value="all">All commits</button></p>`
            : "");
    return (
      `<div class="kit-pull-bar"><button type="button" class="kit-button" data-do="pullBack" data-part="back">${icon("back", 14)}Pull requests</button><span class="kit-space"></span><span class="kit-drawn" title="Open in GitHub">${githubMark(16)}<span class="kit-hidden">Open in GitHub</span></span></div>` +
      `<p class="kit-pull-name">${escape(p.title)} <span class="kit-muted">#${p.number}</span></p>` +
      `<button type="button" class="kit-row kit-overview${state.pullFile ? "" : " is-on"}" data-row data-do="overview"${state.pullFile ? "" : ' aria-current="true"'}>${icon("pull", 14)}Overview</button>` +
      `${commits}${head("Files", files().length)}${tree()}`
    );
  }

  function drawPanel() {
    const panel = area("panel");
    const p = pull();
    if (state.view === "history") panel.innerHTML = historyPanel();
    else if (state.view === "pulls") panel.innerHTML = p ? openedPullPanel(p) : pullListPanel();
    else {
      panel.innerHTML =
        head("Files", files().length) +
        `<div class="kit-controls" data-part="shown"><span class="kit-switch is-drawn"><span class="is-on">Changed</span><span>All</span></span><span class="kit-drawn">${icon("eye", 14)}Ignored</span></div>` +
        tree();
    }
    // One Tab stop in the list, as in the app: the arrow keys move in it.
    const rows = [...panel.querySelectorAll<HTMLElement>("[data-row]")];
    const stop = rows.find((row) => row.hasAttribute("aria-current")) ?? rows[0];
    for (const row of rows) row.tabIndex = -1;
    if (stop) stopAt(stop);
  }

  /** Makes a row the list's Tab stop, in view. */
  function stopAt(row: HTMLElement) {
    for (const other of area("panel").querySelectorAll<HTMLElement>('[data-row][tabindex="0"]')) other.tabIndex = -1;
    row.tabIndex = 0;
    showInPanel(row);
  }

  /** Scrolls the panel (or the diff) to one of its controls, without moving the page (`scrollIntoView` would). */
  function showInPanel(control: HTMLElement, panel = area("panel")) {
    const { top, bottom } = control.getBoundingClientRect();
    const box = panel.getBoundingClientRect();
    if (bottom > box.bottom) panel.scrollTop += bottom - box.bottom + 8;
    else if (top < box.top) panel.scrollTop += top - box.top - 8;
  }

  /* The main area: a pull request's overview, or the diff */

  function overview(p: SamplePull, opened: boolean): string {
    const merge = {
      open: `${p.author} wants to merge <code>${p.head}</code> into <code>${BASE.branch}</code>`,
      draft: `${p.author} wants to merge <code>${p.head}</code> into <code>${BASE.branch}</code>`,
      merged: `${p.author}'s <code>${p.head}</code> was merged into <code>${BASE.branch}</code>`,
      closed: `${p.author} wanted to merge <code>${p.head}</code> into <code>${BASE.branch}</code>`,
    }[p.state];
    const commits = opened
      ? `<div class="kit-aside"><p class="kit-aside-title">Commits</p>${p.commits
          .map(
            (c) =>
              `<button type="button" data-do="pullCommit" data-value="${p.commits.length === 1 ? "" : c.id}"><span class="kit-cut">${escape(c.title)}</span><small>${c.id} · ${c.age}</small></button>`,
          )
          .join("")}</div>`
      : '<p class="kit-muted">Click the pull request in the list to open its files.</p>';
    return `<div class="kit-overview-text"><div><p class="kit-pull-title">${escape(p.title)} <span class="kit-muted">#${p.number}</span></p><p class="kit-facts">${stateTag(p)}<span>${merge}</span></p>${p.description.map(paragraphs).join("")}</div>${commits}</div>`;
  }

  function lineHtml(line: Line, file: SampleFile): string {
    const cell = (side: SideName) => {
      const n = side === "a" ? line.na : line.nb;
      const text = line[side];
      const look = n === null || text === null ? " is-empty" : line.changed ? (side === "a" ? " is-removed" : " is-added") : "";
      const at = n === null ? "" : ` data-side="${side}" data-line="${n}"`;
      const example = n !== null && !card && file.examples.find((e) => e.side === side && e.from === n);
      const dot = example
        ? `<button type="button" class="kit-dot" data-do="example" data-value="${side}${n}" aria-label="Ask why: an example, ${linesText(example)}"></button>`
        : "";
      return `<div class="kit-number kit-number-${side}${look}"${at}>${dot}${n ?? ""}</div><div class="kit-code${look}"${at}>${text === null ? "" : code(text, file.path)}</div>`;
    };
    return `<div class="kit-line">${cell("a")}${cell("b")}</div>`;
  }

  function drawMain() {
    const main = area("main");
    const before = find(".kit-diff");
    const scroll = before ? { top: before.scrollTop, left: before.scrollLeft } : null;
    const file = openFile();
    if (state.view === "pulls" && !file) {
      const p = pull();
      main.innerHTML = p ? overview(p, true) : overview(lookedAt(), false);
      shownDiff = "";
      return;
    }
    const pair = sides();
    if (!file || !pair) return;
    // As in the app: without the commit's id.
    const heading = (s: { name: string; role?: string }) =>
      s.role ? `${s.name} · ${s.role.split(" · ")[0]}` : s.name;
    const name = (side: "A" | "B") => {
      const none = (side === "A" && file.kind === "added") || (side === "B" && file.kind === "deleted");
      return `<div>${badge(side)}<span class="kit-muted kit-cut">${escape(heading(pair[side === "A" ? 0 : 1]))}</span><span class="kit-cut">${none ? "no file" : file.path}</span></div>`;
    };
    const rows = blocks(file)
      .map((block) =>
        "folded" in block && !openedFolds.has(block.key)
          ? `<button type="button" class="kit-fold" data-do="fold" data-value="${block.key}" data-part="fold"><span>${block.folded.length} unchanged lines</span></button>`
          : ("folded" in block ? block.folded : block.lines).map((line) => lineHtml(line, file)).join(""),
      )
      .join("");
    const note =
      held && onWorktree()
        ? `<div class="kit-note" data-part="note"><span>This file changed since it was shown.</span><button type="button" class="kit-button" data-do="reload">Reload</button></div>`
        : "";
    main.innerHTML = `${note}<div class="kit-diff${state.wrap ? " is-wrapped" : ""}" data-part="diff" tabindex="0" role="region" aria-label="Diff of ${file.path}"><div class="kit-lines"><div class="kit-names">${name("A")}${name("B")}</div>${rows}</div></div>`;

    const diff = part("diff") as HTMLElement;
    // The side without a file is narrow, as in the app.
    const share = file.kind === "added" ? 16 : file.kind === "deleted" ? 84 : state.share;
    diff.style.setProperty("--share", String(share / 100));
    // Each side as wide as its longest line (kit.css), so the end of every line can be reached.
    for (const side of ["a", "b"] as const) {
      const longest = Math.max(...file.rows.map((row) => plain(row[side] ?? "").length));
      diff.style.setProperty(`--longest-${side}`, String(longest));
    }
    const key = [pair[0].name, pair[1].name, file.path].join("\0");
    if (key === shownDiff && scroll) diff.scrollTo({ ...scroll, behavior: "instant" });
    else if (file.kind !== "deleted") {
      // Where both sides don't fit, start at B, what the agent wrote, with the edge of A in view.
      const b = diff.querySelector<HTMLElement>(".kit-number-b");
      if (b) diff.scrollTo({ left: b.offsetLeft - 28, behavior: "instant" });
    }
    shownDiff = key;
    drawSelection();
  }

  /* Ask why */

  const linesText = ({ side, from, to }: Selection) =>
    from === to ? `line ${from} of ${side.toUpperCase()}` : `lines ${from}–${to} of ${side.toUpperCase()}`;

  const prepared = (): Example | undefined => {
    const s = selection;
    return s ? openFile()?.examples.find((e) => e.side === s.side && e.from <= s.to && e.to >= s.from) : undefined;
  };

  function answerFor(question: string): string {
    const example = question.trim() === QUESTION ? prepared() : undefined;
    if (!example) return NOT_PREPARED;
    return (pullCommit() && example.commitAnswer) || example.answer;
  }

  /** Marks the selected lines, and puts the Ask why button or the card under them. */
  function drawSelection() {
    const diff = part("diff");
    const lines = find(".kit-lines");
    if (!diff || !lines) return;
    lines.querySelectorAll(".is-selected").forEach((cell) => cell.classList.remove("is-selected"));
    lines.querySelectorAll(".kit-ask, .kit-card").forEach((e) => e.remove());
    const s = selection;
    if (!s) return;
    let end: HTMLElement | undefined;
    for (const cell of lines.querySelectorAll<HTMLElement>(`[data-side="${s.side}"]`)) {
      const n = Number(cell.dataset.line);
      if (n < s.from || n > s.to) continue;
      cell.classList.add("is-selected");
      end = cell;
    }
    if (!end) return;
    const row = end.closest(".kit-line") as HTMLElement;
    const top = row.offsetTop + row.offsetHeight;
    const left = end.offsetLeft;
    /** Puts the button or the card under the lines, where it can be seen: the diff can be wider and longer than its box. */
    const place = (element: HTMLElement, x: number, y: number, room: number) => {
      const most = diff.scrollLeft + diff.clientWidth - element.offsetWidth - 12;
      element.style.top = `${y}px`;
      element.style.left = `${Math.max(diff.scrollLeft + 12, Math.min(x, most))}px`;
      const below = y + element.offsetHeight + room - diff.clientHeight;
      if (below > diff.scrollTop) {
        diff.scrollTo({ top: Math.min(below, Math.max(0, row.offsetTop - 60)), behavior: calm() ? "instant" : "smooth" });
      }
    };
    if (!card) {
      // Not while dragging: the button would lie over the next lines.
      if (drag) return;
      lines.insertAdjacentHTML(
        "beforeend",
        '<button type="button" class="kit-button kit-ask" data-do="open">Ask why</button>',
      );
      place(find(".kit-ask") as HTMLElement, left + 8, top + 6, 6);
      return;
    }
    lines.insertAdjacentHTML(
      "beforeend",
      `<div class="kit-card" data-part="card" role="group" aria-label="Ask why, an example: ${linesText(s)}"></div>`,
    );
    const element = part("card") as HTMLElement;
    // Set from here, as the diff can be wider than its box.
    element.style.width = `${Math.min(440, diff.clientWidth - 24)}px`;
    drawCard();
    place(element, left, top + 8, 12);
  }

  function drawCard() {
    const element = part("card");
    if (!element || !card || !selection) return;
    const { name, model } = AGENTS[state.agent];
    const about = onWorktree() ? "worktree" : pull() && !pullCommit() ? "pull" : "commit";
    const top = `<div class="kit-card-top"><b>Ask why</b><span class="kit-tag">Preview</span><span class="kit-muted kit-cut">${linesText(selection)}</span><span class="kit-space"></span><button type="button" class="kit-quiet" data-do="close" aria-label="Close">${icon("close", 15)}</button></div>`;
    const asked = `<p class="kit-asked">${escape(card.question)}</p>`;
    let body = "";
    if (card.step === "question") {
      body =
        `<textarea data-main aria-label="Your question" rows="2" maxlength="2000">${escape(card.question)}</textarea><p class="kit-small">${sentNote(about, state.agent)}</p>` +
        `<div class="kit-actions"><span class="kit-switch" role="group" aria-label="Agent to ask">${choice("agent", "claude", "Claude Code", state.agent === "claude")}${choice("agent", "codex", "Codex", state.agent === "codex")}</span><span class="kit-space"></span><button type="button" class="kit-button is-main" data-do="send">Ask ${name}</button></div>`;
    } else if (card.step === "asking") {
      body = `${asked}<p class="kit-wait">Asking ${name}…</p><div class="kit-actions"><span class="kit-space"></span><button type="button" class="kit-button" data-main data-do="stop">Stop</button></div>`;
    } else {
      const note =
        card.answer === NOT_PREPARED
          ? ""
          : `<p class="kit-small">${name} (${model}) worked this out from the diff. It didn't write the change and doesn't remember it, so treat it as a likely reason, not a fact.</p>`;
      body =
        `${asked}<div class="kit-answer">${paragraphs(card.answer)}</div>${note}` +
        `<div class="kit-actions"><span class="kit-small">${COPY_RESULT[card.copy]}</span><span class="kit-space"></span><button type="button" class="kit-button" data-main data-do="copy">Copy for agent</button><button type="button" class="kit-button" data-do="again">Ask again</button></div>`;
    }
    element.innerHTML = `${top}<div class="kit-card-body"><p class="kit-example">${EXAMPLE}</p>${body}</div>`;
  }

  /** What "Copy for agent" copies: shorter than the app's (src/agentPrompt.ts), with the same parts. */
  function prompt(): string {
    const pair = sides();
    const quoted = (text: string) => text.split("\n").map((line) => `> ${line}`.trimEnd()).join("\n");
    if (!pair || !selection || !card) return "";
    const named = (i: number) => [pair[i].name, pair[i].id].filter(Boolean).join(" · ");
    return [
      "I'm reviewing a change in ClueDiff, a diff viewer, and want to go further than its Ask why answer.",
      "",
      `- File: ${openFile()?.path}`,
      `- A (left): ${named(0)}`,
      `- B (right): ${named(1)}`,
      `- Selected: ${linesText(selection)}`,
      "",
      "These files are the made-up ones of cluediff.com: they aren't on this computer.",
      "",
      "My question was:",
      "",
      quoted(card.question),
      "",
      "The example answer (a likely reason, not a fact):",
      "",
      quoted(card.answer),
      "",
      "My follow-up: ",
    ].join("\n");
  }

  /* Drawing */

  /**
   * Keeps the focus where it was: the same control, if it is still there
   * after being drawn again; else the next one in the same part (the card's
   * main control, the menu of commits, the list, the diff), never the page's top.
   */
  function keepFocus(draw: () => void) {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || !host.contains(active)) return draw();
    const { do: action, value, change } = active.dataset;
    const inPanel = active.closest(".kit-panel") !== null;
    const inCard = active.closest(".kit-card") !== null;
    draw();
    if (host.contains(document.activeElement)) return;
    const same = [...host.querySelectorAll<HTMLElement>("[data-do], [data-change]")].find(
      (e) => e.dataset.do === action && e.dataset.value === value && e.dataset.change === change && !e.matches(":disabled"),
    );
    const next =
      same ??
      (inCard ? find(".kit-card [data-main]") : null) ??
      (action === "pullStep" ? find('[data-change="pullCommit"]') : null) ??
      (inPanel ? find('.kit-panel [data-row][tabindex="0"]') : null) ??
      part("diff");
    if (next?.matches("[data-row]")) stopAt(next);
    else if (next?.closest(".kit-panel")) showInPanel(next);
    next?.focus({ preventScroll: true });
  }

  function drawPoint() {
    host.querySelectorAll(".is-pointed").forEach((e) => e.classList.remove("is-pointed"));
    if (pointed) part(pointed)?.classList.add("is-pointed");
  }

  const draw = () =>
    keepFocus(() => {
      drawTabs();
      drawBar();
      drawRail();
      drawPanel();
      drawMain();
      drawPoint();
    });

  function clearAsk() {
    clearTimeout(answering);
    selection = null;
    card = null;
    say("");
  }

  function ask() {
    if (!card) return;
    const asked = card;
    asked.step = "asking";
    asked.copy = "none";
    keepFocus(drawCard);
    say(`Asking ${AGENTS[state.agent].name}…`);
    emit("ask");
    answering = setTimeout(
      () => {
        if (card !== asked) return;
        asked.step = "answer";
        asked.answer = answerFor(asked.question);
        keepFocus(drawSelection);
        say(`The example answer: ${asked.answer.replace(/`/g, "")}`);
        emit("answer");
      },
      calm() ? 50 : ANSWER_MS,
    );
  }

  function openCard() {
    card = { step: "question", question: QUESTION, answer: "", copy: "none" };
    draw();
    emit("open");
    find('[data-do="send"]')?.focus({ preventScroll: true });
  }

  /** Once another file is opened, the changed one is read again when it comes back. */
  const letGo = () => {
    held = false;
  };

  function showPullCommit(id: string | null) {
    clearAsk();
    state.pullCommit = id;
    // The same file if this commit changes it too, else its first one.
    const list = files();
    if (!list.some((f) => f.path === state.pullFile)) state.pullFile = list[0].path;
    draw();
    emit("commit");
  }

  const actions: Record<string, (value: string) => void> = {
    view(value) {
      clearAsk();
      state.view = value as View;
      if (value !== "history" && state.commit) {
        state.commit = null;
        state.file = STORY.file;
      }
      draw();
      emit("view");
    },
    wrap() {
      state.wrap = !state.wrap;
      draw();
    },
    refresh() {
      clearAsk();
      letGo();
      draw();
      find('[data-part="refresh"]')?.classList.add("is-spinning");
      emit("refresh");
    },
    reload() {
      clearAsk();
      letGo();
      draw();
      emit("reload");
    },
    folder(value) {
      if (!closedFolders.delete(value)) closedFolders.add(value);
      keepFocus(drawPanel);
    },
    fold(value) {
      openedFolds.add(value);
      draw();
    },
    file(value) {
      clearAsk();
      if (state.view === "pulls") state.pullFile = value;
      else {
        if (value !== state.file) letGo();
        state.file = value;
      }
      draw();
      emit("file");
    },
    commit(value) {
      clearAsk();
      letGo();
      state.commit = value;
      state.file = files()[0].path;
      draw();
      emit("commit");
    },
    back() {
      clearAsk();
      state.commit = null;
      state.file = STORY.file;
      draw();
      emit("commit");
    },
    pullList(value) {
      state.pullList = value as WindowState["pullList"];
      looked = null;
      draw();
    },
    pull(value) {
      clearAsk();
      looked = Number(value);
      Object.assign(state, { pull: looked, pullFile: null, pullCommit: null });
      draw();
      emit("pull");
    },
    pullBack() {
      clearAsk();
      Object.assign(state, { pull: null, pullFile: null, pullCommit: null });
      draw();
      emit("pull");
    },
    overview() {
      clearAsk();
      state.pullFile = null;
      draw();
      emit("file");
    },
    pullCommit: (value) => showPullCommit(value || null),
    pullStep(value) {
      const commits = pull()?.commits ?? [];
      const at = commits.findIndex((c) => c.id === state.pullCommit);
      const to = { before: at - 1, after: at + 1 }[value] ?? -1;
      showPullCommit(commits[to]?.id ?? null);
    },
    example(value) {
      const found = openFile()?.examples.find((e) => e.side === value[0] && e.from === Number(value.slice(1)));
      if (!found) return;
      selection = { side: found.side, from: found.from, to: found.to };
      openCard();
    },
    open: openCard,
    close() {
      clearAsk();
      draw();
      part("diff")?.focus({ preventScroll: true });
      emit("close");
    },
    agent(value) {
      state.agent = value as Agent;
      keepFocus(drawCard);
    },
    send() {
      if (card && card.question.trim() === "") card.question = QUESTION;
      ask();
    },
    stop() {
      clearTimeout(answering);
      if (card) card.step = "question";
      say("");
      keepFocus(drawCard);
    },
    again() {
      // A new card, so a copy that ends late doesn't report on the next answer.
      if (card) card = { ...card, step: "question", copy: "none" };
      say("");
      keepFocus(drawCard);
    },
    copy() {
      const asked = card;
      const done = (copied: boolean) => {
        if (!asked || card !== asked) return;
        asked.copy = copied ? "copied" : "failed";
        keepFocus(drawCard);
        say(COPY_RESULT[asked.copy]);
        if (copied) emit("copy");
      };
      // Not there on a page without https, or refused by the browser.
      if (!navigator.clipboard) return done(false);
      navigator.clipboard.writeText(prompt()).then(
        () => done(true),
        () => done(false),
      );
    },
  };

  /* What the visitor does */

  host.addEventListener("click", (event) => {
    const control = (event.target as Element).closest<HTMLElement>("[data-do]");
    if (!control?.dataset.do) return;
    pointed = null;
    actions[control.dataset.do](control.dataset.value ?? "");
    drawPoint();
  });

  host.addEventListener("change", (event) => {
    const field = event.target as HTMLSelectElement;
    if (field.dataset.change) actions[field.dataset.change](field.value);
  });

  host.addEventListener("input", (event) => {
    if (card && event.target instanceof HTMLTextAreaElement) card.question = event.target.value;
  });

  host.addEventListener("keydown", (event) => {
    const target = event.target as HTMLElement;
    if (event.key === "Escape") {
      if (card || selection) actions.close("");
      else if (pull() && target.closest(".kit-panel")) actions.pullBack("");
      else return;
      event.stopPropagation();
    } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing && target.matches("textarea")) {
      event.preventDefault();
      actions.send("");
    } else if ((event.key === "ArrowDown" || event.key === "ArrowUp") && target.matches("[data-row]")) {
      const rows = [...area("panel").querySelectorAll<HTMLElement>("[data-row]")];
      const next = rows[rows.indexOf(target) + (event.key === "ArrowDown" ? 1 : -1)];
      event.preventDefault();
      event.stopPropagation();
      if (!next) return;
      stopAt(next);
      next.focus({ preventScroll: true });
      if (next.dataset.do === "pull") {
        looked = Number(next.dataset.value);
        for (const row of rows) row.toggleAttribute("aria-current", false);
        next.setAttribute("aria-current", "true");
        drawMain();
      }
    }
  });

  // Dragging over lines selects them, whole, on one side. With a finger only
  // from the line numbers: on the code, it scrolls.
  const lineAt = (element: Element | null) => {
    const cell = element?.closest<HTMLElement>("[data-line]");
    if (!cell || !host.contains(cell)) return null;
    return { side: cell.dataset.side as SideName, line: Number(cell.dataset.line) };
  };
  host.addEventListener("pointerdown", (event) => {
    const target = event.target as Element;
    if (event.button !== 0 || target.closest("button, .kit-card")) return;
    if (event.pointerType === "touch" && !target.closest(".kit-number")) return;
    const at = lineAt(target);
    if (!at) return;
    clearAsk();
    drag = { side: at.side, from: at.line };
    selection = { side: at.side, from: at.line, to: at.line };
    drawSelection();
    host.setPointerCapture(event.pointerId);
    event.preventDefault();
  });
  host.addEventListener("pointermove", (event) => {
    if (!drag) return;
    const at = lineAt(document.elementFromPoint(event.clientX, event.clientY));
    if (!at || at.side !== drag.side) return;
    selection = { side: drag.side, from: Math.min(drag.from, at.line), to: Math.max(drag.from, at.line) };
    drawSelection();
  });
  host.addEventListener("pointerup", () => {
    if (!drag) return;
    drag = null;
    drawSelection();
    emit("select");
  });
  // The browser took over, to scroll: nothing was chosen.
  host.addEventListener("pointercancel", () => {
    if (!drag) return;
    drag = null;
    selection = null;
    drawSelection();
  });

  draw();

  return {
    show(next) {
      clearAsk();
      saved = held = false;
      openedFolds.clear();
      closedFolders.clear();
      Object.assign(state, next);
      if (next.pull !== undefined) looked = next.pull;
      // From its start again, also when the same file is shown.
      shownDiff = "";
      draw();
    },
    select({ side, from, to }) {
      clearAsk();
      selection = { side, from, to };
      draw();
    },
    card(step) {
      if (!selection) return;
      clearTimeout(answering);
      card = {
        step: step === "question" ? "question" : "answer",
        question: QUESTION,
        answer: answerFor(QUESTION),
        copy: step === "copied" ? "copied" : "none",
      };
      draw();
    },
    ask() {
      if (!selection) return;
      clearTimeout(answering);
      card = { step: "question", question: QUESTION, answer: "", copy: "none" };
      draw();
      ask();
    },
    agentSaves() {
      if (saved) return;
      clearAsk();
      saved = true;
      held = onWorktree() && state.file === STORY.file;
      if (held) say("This file changed since it was shown.");
      draw();
      find('[data-part="refresh"]')?.classList.add("is-spinning");
    },
    point(next) {
      pointed = next;
      drawPoint();
      const row = next && part(next);
      const box = row?.parentElement?.closest<HTMLElement>('.kit-panel, [data-part="diff"]');
      if (row && box && row.offsetHeight < box.clientHeight) showInPanel(row, box);
    },
  };
}
