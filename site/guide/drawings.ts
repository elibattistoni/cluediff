/*
 * What side B draws for the steps that aren't in the app's window: the disk
 * image, the start screen, the panel, and what the guide's own text holds,
 * such as a command or the shortcuts. That text is taken from the page, not
 * written again, so it can't differ from the guide.
 */
import { icon } from "../kit/icons";
import { FILES, WORKTREE } from "../kit/project";
import { escape } from "../kit/text";
import type { Agent } from "../kit/window";
import { type Drawing, SENT } from "./scenes";

export interface DrawingOptions {
  /** The step on screen, for a drawing of its own code. */
  step: () => HTMLElement | undefined;
  agent: () => Agent;
  /** The problem to show, by its address, and whether the reader solved it. */
  problem: () => { id: string; solved: boolean };
  onSolved: () => void;
}

export interface Drawings {
  show(drawing: Drawing): void;
}

const AGENT = {
  claude: { name: "Claude Code", company: "Anthropic" },
  codex: { name: "Codex", company: "OpenAI" },
} as const;

const PANEL = [
  ["1 · Terminal command", "Install command"],
  ["2 · Claude Code", "Install plugin"],
  ["3 · Codex", "Install plugin"],
] as const;

const NETWORK = [
  ["Comparing A and B", "offline"],
  ["History", "offline"],
  ["Ask why", "when you press Ask"],
  ["Installing or updating the plugins", "when you start it"],
  ["Pull requests, coming next", "through your GitHub CLI, and git"],
] as const;

/** What to undo in the ChatGPT app, and where (docs/guide/uninstalling.md, "The full list"). */
export const UNDO = [
  ["Open with → ClueDiff", "~/.codex/config.toml"],
  ["The Open in ClueDiff action", "each project's Environment settings"],
] as const;

const rows = (list: readonly (readonly [string, string])[]) =>
  `<dl class="draw-rows">${list
    .map(([what, value]) => `<div><dt>${what}</dt><dd class="${value === "offline" ? "is-yes" : ""}">${value}</dd></div>`)
    .join("")}</dl>`;

const level = (element: Element) => Number(/^H([2-6])$/.exec(element.tagName)?.[1] ?? 0);

/** What follows a heading, up to the next heading of its level or higher; with `flat`, up to any. */
export function under(heading: HTMLElement, flat = false): HTMLElement[] {
  const out: HTMLElement[] = [];
  for (let next = heading.nextElementSibling; next; next = next.nextElementSibling) {
    const at = level(next);
    if (at && (flat || at <= level(heading))) break;
    out.push(next as HTMLElement);
  }
  return out;
}

const byId = (id: string) => document.getElementById(id);
/* In the full text: on a narrow page a section can hold side B too, with a table drawn before. */
const tableOf = (section: string) => byId(section)?.querySelector(".guide-full table") ?? null;

/** The table of shortcuts: where, the keys and what they do. */
const shortcuts = () =>
  [...(tableOf("keyboard-shortcuts")?.querySelectorAll("tbody tr") ?? [])].map((row) =>
    [...row.children].map((cell) => cell.textContent ?? ""),
  );

/** The pressed keys, as the guide's table names them. */
function pressed(event: KeyboardEvent): string {
  const names: Record<string, string> = {
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    Escape: "Esc",
    " ": "Space",
    PageUp: "Page Up",
    PageDown: "Page Down",
    "{": "[",
    "}": "]",
  };
  const key = names[event.key] ?? (event.key.length === 1 ? event.key.toUpperCase() : event.key);
  const shift = event.shiftKey ? (event.metaKey ? "⇧" : "Shift+") : "";
  return `${event.metaKey ? "⌘" : ""}${event.ctrlKey ? "Ctrl+" : ""}${shift}${key}`;
}

/** Whether a row's keys, such as "⌘1 to ⌘8" or "Enter (or a double-click)", name the pressed ones. */
export function usesKeys(row: string, keys: string): boolean {
  if (row === "⌘1 to ⌘8") return /^⌘[1-8]$/.test(keys);
  return row
    .replace(/\(.*\)/, "")
    .split(/, | or /)
    .some((name) => name.trim() === keys);
}

export function mountDrawings(host: HTMLElement, options: DrawingOptions): Drawings {
  /** Pressed in the panel, for as long as the page is open. */
  const installed = new Set<number>();
  let shown: Drawing | null = null;

  const html: { [Name in Drawing["draw"]]: (drawing: Extract<Drawing, { draw: Name }>) => string } = {
    network: () => rows(NETWORK),

    undo: () => rows(UNDO),

    disk: () =>
      '<div class="draw-disk"><button type="button" data-draw="move"><span class="draw-logo"></span>ClueDiff</button>' +
      `<span class="draw-to">${icon("arrow", 30)}</span><p><span class="draw-folder"></span>Applications</p></div>` +
      '<p class="draw-note" role="status">Press the app to move it. Only a drawing: nothing is installed.</p>',

    home: ({ git }) =>
      `<div class="draw-home"><span class="draw-logo"></span><strong>ClueDiff</strong><span class="draw-button${git ? "" : " is-main"}">Open repository…</span>` +
      `<p class="draw-git${git ? " is-on" : ""}">git 2.50.1 · <u>Change git…</u></p></div>`,

    panel: ({ at, installed: before }) => {
      const has = (i: number) => (before ? i === 0 : installed.has(i));
      const steps = PANEL.map(([name, button], i) => {
        const waits = i > 0 && !has(0);
        const control = has(i)
          ? `<span class="is-yes">Installed</span>${before && i === at ? '<span class="draw-button is-main">Remove command</span>' : ""}`
          : `<button type="button" class="draw-button${i === at ? " is-main" : ""}" data-draw="install" data-value="${i}"${waits ? " disabled" : ""}>${button}</button>`;
        return `<li class="${i === at ? "is-on" : ""}"><b>${name}</b><span class="draw-controls">${control}</span>${waits ? "<small>Needs the terminal command</small>" : ""}</li>`;
      });
      return `<div class="draw-panel"><p>Use with Claude Code / Codex</p><ol>${steps.join("")}</ol><small>Only a drawing: nothing is installed from this page.</small></div>`;
    },

    code: ({ under: from, at = 0 }) => {
      const id = typeof from === "object" ? from[options.agent()] : from;
      const heading = id ? byId(id) : null;
      const blocks = heading
        ? under(heading).flatMap((e) => (e.matches("pre") ? [e] : [...e.querySelectorAll<HTMLElement>("pre")]))
        : [...(options.step()?.querySelectorAll<HTMLElement>(":scope > p code") ?? [])].slice(-1);
      const text = (blocks[at]?.textContent ?? "").trim();
      const words = escape(text).replace(/\S+/g, "<span>$&</span>");
      return `<div class="draw-command"><pre class="draw-code">${words}</pre><button type="button" class="draw-button" data-draw="copy">Copy</button><p class="kit-hidden" role="status"></p></div>`;
    },

    asked: () =>
      '<div class="draw-chat"><p class="is-mine">open this in ClueDiff</p>' +
      `<p class="is-tool"><span class="is-yes">●</span> cluediff ~/projects/${WORKTREE.folder}</p>` +
      `<p>It's open in ClueDiff: the ${WORKTREE.branch} worktree, ${FILES.length} files changed.</p></div>`,

    sent: ({ rows = [], mark }) => {
      const { name, company } = AGENT[options.agent()];
      const item = (what: string, note: string, kind: string) => `<li class="${kind}"><span>${what}</span><small>${note}</small></li>`;
      return (
        `<ul class="draw-sent">${SENT.map(([what, note], i) => item(what, note, rows.includes(i) ? "is-on" : "")).join("")}` +
        `${item("Anything else in your repository", "never sent", mark === "rest" ? "is-off is-on" : "is-off")}</ul>` +
        `<p class="draw-to-agent${mark === "to" ? " is-on" : ""}">To <b>your own ${name}</b>, and so to ${company}</p>`
      );
    },

    keys: ({ rows }) =>
      '<p class="draw-pressed" role="status"><span>Press a key</span></p>' +
      `<ul class="draw-keys">${shortcuts()
        .filter(([where, keys]) => rows.test(`${where}: ${keys}`))
        .map(([where, keys, does]) => `<li data-keys="${escape(keys)}"><b>${escape(keys)}</b><span>${escape(does)} <small>${escape(where)}</small></span></li>`)
        .join("")}</ul><p class="draw-note">The rows that use it light up. Your browser may keep some keys for itself.</p>`,

    table: () => "",

    fact: ({ big, text }) => `<p class="draw-fact"><strong>${big}</strong>${text}</p>`,

    problem: () => {
      const solved = options.problem().solved;
      return (
        '<div class="draw-problem"><p class="draw-message"></p><div class="draw-fix"></div>' +
        `<button type="button" class="draw-button${solved ? "" : " is-main"}" data-draw="solved">${solved ? "Open it again" : "This fixed it"}</button></div>`
      );
    },
  };

  /** The parts taken from the page as they are, with their links. */
  function fill(drawing: Drawing) {
    if (drawing.draw === "table") {
      const table = tableOf(drawing.of)?.cloneNode(true) as HTMLTableElement | undefined;
      if (!table) return;
      const column = drawing.column === "agent" ? (options.agent() === "claude" ? 1 : 2) : drawing.column;
      table.className = "draw-table";
      for (const row of table.rows) {
        for (const cell of [...row.cells].slice(3)) cell.remove();
        row.cells[column]?.classList.add("is-on");
      }
      host.replaceChildren(table);
    }
    if (drawing.draw === "problem") {
      const heading = byId(options.problem().id);
      if (!heading) return;
      const copies = (nodes: Iterable<Node>) => [...nodes].map((node) => node.cloneNode(true));
      host.querySelector(".draw-message")?.replaceChildren(...copies(heading.childNodes));
      host.querySelector(".draw-fix")?.replaceChildren(...copies(under(heading, true)));
    }
  }

  function draw() {
    if (!shown) return;
    host.className = `draw draw-${shown.draw}-scene`;
    // Each drawing gets its own kind: `shown.draw` picks the function that takes it.
    host.innerHTML = (html[shown.draw] as (drawing: Drawing) => string)(shown);
    fill(shown);
  }

  const say = (text: string) => {
    const status = host.querySelector('[role="status"]');
    if (status) status.textContent = text;
  };

  host.addEventListener("click", (event) => {
    const button = (event.target as Element).closest<HTMLButtonElement>("[data-draw]");
    if (!button) return;
    const what = button.dataset.draw;
    if (what === "move") {
      button.closest(".draw-disk")?.classList.add("is-moved");
      say("Moved. On your Mac, open it from Applications.");
    } else if (what === "install") {
      installed.add(Number(button.dataset.value));
      draw();
      host.querySelector<HTMLElement>("button:not(:disabled)")?.focus({ preventScroll: true });
    } else if (what === "copy") {
      const done = (text: string) => {
        button.textContent = text;
        say(text);
      };
      const failed = () => done("Select it and press ⌘C");
      // Not there on a page without https, or refused by the browser.
      if (!navigator.clipboard) return failed();
      navigator.clipboard.writeText(host.querySelector("pre")?.textContent ?? "").then(() => done("Copied"), failed);
    } else if (what === "solved") {
      options.onSolved();
      draw();
      host.querySelector<HTMLElement>("[data-draw]")?.focus({ preventScroll: true });
    }
  });

  // Only shows what was pressed: every key still does what it does on the page.
  document.addEventListener("keydown", (event) => {
    if (shown?.draw !== "keys" || host.hidden || !host.isConnected) return;
    if ((event.target as Element).matches("input, textarea, select")) return;
    if (["Shift", "Meta", "Control", "Alt", "Tab"].includes(event.key) && !event.ctrlKey) return;
    if (["Meta", "Control"].includes(event.key)) return;
    const keys = pressed(event);
    say(keys);
    let first: HTMLElement | undefined;
    for (const row of host.querySelectorAll<HTMLElement>("[data-keys]")) {
      const hit = usesKeys(row.dataset.keys ?? "", keys);
      row.classList.toggle("is-on", hit);
      if (hit) first ??= row;
    }
    first?.scrollIntoView({ block: "nearest" });
  });

  return {
    show(drawing) {
      shown = drawing;
      draw();
      host.scrollTop = 0;
      // On a small screen the marked rows can be below the edge.
      const marked = drawing.draw === "sent" ? [...host.querySelectorAll(".is-on")].pop() : undefined;
      if (marked) host.scrollTop = Math.max(0, marked.getBoundingClientRect().bottom - host.getBoundingClientRect().bottom + 16);
    },
  };
}
