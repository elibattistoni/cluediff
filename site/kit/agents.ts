/*
 * The places ClueDiff is opened from, drawn small (docs/site.md, "The working
 * copy of the app"): Claude Code in a terminal and in the Claude desktop app,
 * Codex in the ChatGPT app, and the `cluediff` command. What each one can do
 * follows docs/guide/works-with.md. Only the controls that open ClueDiff can
 * be pressed; the rest is a drawing.
 */
import { icon } from "./icons";
import { FILES, type SampleFile, STORY, WORKTREE } from "./project";
import { counts, kindBadge } from "./window";

export type Place = "terminal" | "desktop" | "chatgpt" | "shell";

export interface AgentOptions {
  /** The visitor opened ClueDiff: on the whole worktree, or on one file's diff (`STORY.file`). */
  onOpen?: (what: "worktree" | "file", place: Place) => void;
}

export interface AgentWindow {
  show(place: Place): void;
}

const LIGHTS = '<span class="kit-lights" aria-hidden="true"><i></i><i></i><i></i></span>';
const BUTTON = `Open in ClueDiff: ${WORKTREE.branch} · ${FILES.length} files`;
const ASKED = "Try a failed sync again, don't show the error at once";
const DONE = "Done. A failed sync is tried again, up to 3 times in all.";

const named = (path: string): SampleFile => FILES.find((f) => f.path === path) as SampleFile;
const push = named(STORY.file);
const backoff = named(STORY.addedFile);

const title = (text: string) => `<div class="kit-title">${LIGHTS}${text}</div>`;

const terminal = () =>
  `${title("Claude Code in a terminal")}<div class="kit-terminal">` +
  `<p><span class="kit-muted">&gt;</span> ${ASKED}</p>` +
  `<p><span class="kit-plus">●</span> Edit ${push.path} <span class="kit-muted">+${push.added} −${push.removed}</span></p>` +
  `<p><span class="kit-plus">●</span> Write ${backoff.path} <span class="kit-muted">+${backoff.added}</span></p>` +
  `<p><span class="kit-plus">●</span> ${DONE}</p>` +
  `<button type="button" class="kit-terminal-button" data-open="worktree">[ ${BUTTON} ]</button>` +
  '<p class="kit-prompt">&gt;</p>' +
  '<p class="kit-keys">Press it with <kbd>Ctrl+X</kbd> <kbd>Tab</kbd> <kbd>Enter</kbd></p></div>';

const desktop = () => {
  const kinds = (kind: SampleFile["kind"]) => FILES.filter((f) => f.kind === kind).length;
  return (
    `${title("Claude desktop app · Code")}<div class="kit-desktop"><div class="kit-chats" aria-hidden="true"><span class="is-on">Retry failed syncs</span><span>Search in titles</span><span>Node 24</span></div>` +
    `<div class="kit-chat"><p class="kit-mine">${ASKED}</p><p class="kit-tool">Edited ${kinds("modified")} files, added ${kinds("added")}, deleted ${kinds("deleted")}</p><p>${DONE}</p>` +
    `<button type="button" class="kit-chat-button" data-open="worktree">${BUTTON}</button><p class="kit-reply">Reply to Claude…</p></div></div>`
  );
};

/** One file from Review, or the whole worktree from the Environment menu. */
const chatgpt = (whole: boolean) => {
  const tab = (value: string, text: string, on: boolean) =>
    `<button type="button" data-from="${value}" aria-pressed="${on}">${text}</button>`;
  const file = (f: SampleFile, on: boolean) =>
    `<div class="kit-review${on ? " is-on" : ""}">${kindBadge(f.kind)}<span class="kit-cut">${f.path}</span>${counts(f)}</div>`;
  const review =
    file(push, true) +
    `<div class="kit-menu"><span>Copy path</span><span>Open with${icon("chevron", 13)}</span><button type="button" data-open="file"><span class="kit-logo"></span>ClueDiff</button></div>` +
    file(backoff, false);
  const environment =
    `<p class="kit-mine">${ASKED}</p><p>${DONE}</p>` +
    `<div class="kit-menu"><span>${icon("worktree", 14)}Detached worktree</span><span>Environment</span><button type="button" data-open="worktree">${icon("terminal", 14)}Open in ClueDiff</button></div>`;
  return (
    `${title("Codex in the ChatGPT app")}<div class="kit-chat"><span class="kit-switch" role="group" aria-label="What to open">${tab("file", "One file, from Review", !whole)}${tab("worktree", "The whole worktree", whole)}</span>` +
    `${whole ? environment : review}<p class="kit-reply">Ask Codex…</p></div>`
  );
};

const shell = () => {
  const line = (command: string, says: string, opens: "worktree" | "file") =>
    `<button type="button" class="kit-command" data-open="${opens}"><span class="kit-muted" aria-hidden="true">$</span><span>${command}</span><small>${says}</small></button>`;
  return (
    `${title("Any terminal")}<div class="kit-terminal">` +
    line("cluediff .", "the worktree you're in", "worktree") +
    line(`cluediff ${STORY.file}`, "the diff of one file", "file") +
    line("!cluediff .", "the same, typed in Codex CLI", "worktree") +
    '<p class="kit-prompt is-bare"><span class="kit-muted">$</span> <span class="kit-caret"></span></p></div>'
  );
};

export function mountAgent(host: HTMLElement, place: Place, options: AgentOptions = {}): AgentWindow {
  let whole = false;
  let shown = place;
  host.classList.add("kit");
  const draw = () => {
    const inside = { terminal, desktop, chatgpt: () => chatgpt(whole), shell }[shown]();
    host.innerHTML = `<div class="kit-window kit-agent">${inside}</div>`;
  };
  host.addEventListener("click", (event) => {
    const button = (event.target as Element).closest<HTMLElement>("[data-open], [data-from]");
    if (!button) return;
    const { open, from } = button.dataset;
    if (from) {
      whole = from === "worktree";
      draw();
      host.querySelector<HTMLElement>(`[data-from="${from}"]`)?.focus({ preventScroll: true });
    }
    if (open === "worktree" || open === "file") options.onOpen?.(open, shown);
  });
  draw();
  return {
    show(next) {
      shown = next;
      draw();
    },
  };
}
