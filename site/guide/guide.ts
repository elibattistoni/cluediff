/*
 * The guide as a ClueDiff window (CD-443; docs/site.md, "The guide page").
 * The page already holds every section (index.html, render.mjs). This shows
 * one at a time: its steps as side A, what they look like in the app as
 * side B (scenes.ts), and its full text folded under them.
 *
 * Every address of the page keeps working, as installed apps link to them: a
 * section's opens it, and one inside the full text unfolds that too.
 */
import { type AgentWindow, mountAgent, type Place } from "../kit/agents";
import { icon, type IconName } from "../kit/icons";
import { PULL_STORY, STORY } from "../kit/project";
import { type Agent, type AppWindow, mountWindow, type WindowState } from "../kit/window";
import { type Drawings, mountDrawings } from "./drawings";
import { type AppScene, type Drawing, moreOf, SCENES } from "./scenes";

/** The section shown at cluediff.com/guide/ itself. */
const FIRST = "quick-start";
/** Side A's share of the width, in percent: at the start, the least and the most. */
const SHARE = { start: 44, min: 30, max: 64 };
/** The least width of side B, in px: narrower, the app's bar doesn't fit. The same as in guide.css. */
const LEAST_B = 300;

const byId = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const all = (selector: string, inside: ParentNode = document) => [...inside.querySelectorAll<HTMLElement>(selector)];

const main = byId("page-main");
const body = byId("page-body");
const see = byId("page-see");
const contents = byId("page-contents");
const path = byId("page-path");
const problems = byId("page-problems");
const find = byId<HTMLInputElement>("page-find");
const agentMenu = byId<HTMLSelectElement>("page-agent");
const divider = byId("page-divider");
const sections = all(".guide-section");
const links = new Map(all("a", contents).map((link) => [link.getAttribute("href")?.slice(1) ?? "", link]));
/** One column, the page itself scrolls, and side B sits inside the step. */
const narrow = matchMedia("(max-width: 899px)");

/* ---------- What the browser remembers: on this computer only ---------- */

const KEY = "cluediff-guide";
interface Kept {
  agent: Agent;
  /** The sections read to their last step, and the problems marked as solved, by their addresses. */
  read: string[];
  solved: string[];
}
/** The problems of "When something doesn't work": each has its own address. */
const PROBLEMS = all("h4", byId("troubleshooting"));
const isProblem = (id: unknown) => PROBLEMS.some((heading) => heading.id === id);

function kept(): Kept {
  const none: Kept = { agent: "claude", read: [], solved: [] };
  try {
    const value = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Kept> | null;
    return {
      agent: value?.agent === "codex" ? "codex" : "claude",
      read: Array.isArray(value?.read) ? value.read.filter((id) => links.has(id)) : [],
      solved: Array.isArray(value?.solved) ? value.solved.filter(isProblem) : [],
    };
  } catch {
    // Storage off, or not ours: the guide works the same, it only forgets.
    return none;
  }
}
const memory = kept();
function keep() {
  try {
    localStorage.setItem(KEY, JSON.stringify(memory));
  } catch {
    // As above.
  }
}

/* ---------- The section on screen ---------- */

let section = sections[0];
let step = 0;
/** The problem side B shows: the one picked in the list or named by the address. */
let problem = PROBLEMS[0].id;

const stepsOf = (of: HTMLElement) => all(".guide-step", of);
const fullOf = (of: HTMLElement) => of.querySelector<HTMLElement>(".guide-full");
const foldOf = (of: HTMLElement) => of.querySelector<HTMLButtonElement>(".guide-fold");

const START: Partial<WindowState> = {
  view: "files",
  file: STORY.file,
  commit: null,
  split: false,
  pullList: "open",
  pull: null,
  pullFile: null,
  pullCommit: null,
  // Side B is often too narrow for both halves of a diff with its lines whole.
  wrap: true,
  share: 50,
};

const PLACES: Record<Place, string> = {
  terminal: "Claude Code in a terminal",
  desktop: "Claude desktop app",
  chatgpt: "ChatGPT app",
  shell: "a terminal",
};
const NAMES: Partial<Record<Drawing["draw"], string>> = { keys: "your keyboard", problem: "the message, and its fix" };

/* Side B holds one of three: the app, a place it is opened from, or a drawing. Each is made when first needed. */
const hosts = { app: document.createElement("div"), place: document.createElement("div"), drawing: document.createElement("div") };
byId("page-scene").append(...Object.values(hosts));
let app: AppWindow | null = null;
let place: AgentWindow | null = null;
let drawings: Drawings | null = null;
/** ClueDiff was opened from a place: pressing the step shows the place again. */
let opened = false;
let saving: ReturnType<typeof setTimeout> | undefined;

function showHost(which: keyof typeof hosts, name: string) {
  for (const [key, host] of Object.entries(hosts)) host.hidden = key !== which;
  byId("page-name-b").textContent = name;
}

function showApp(scene: AppScene) {
  showHost("app", "ClueDiff");
  byId("page-scene").classList.toggle("has-card", scene.ask !== undefined);
  app ??= mountWindow(hosts.app, { label: "What you see in ClueDiff: a working example with made-up code" });
  app.show({ ...START, ...scene.show, agent: memory.agent });
  if (scene.ask) app.select(scene.show.view === "pulls" ? PULL_STORY.lines : STORY.lines);
  if (scene.ask && scene.ask !== "select") app.card(scene.ask);
  if (scene.saves && scene.point) app.agentSaves();
  else if (scene.saves) saving = setTimeout(() => app?.agentSaves(), 700);
  app.point(scene.point ?? null);
}

/** Side B: the current step's scene, next to the steps or, on a narrow page, inside the step. */
function drawScene() {
  clearTimeout(saving);
  opened = false;
  const current = stepsOf(section)[step];
  const scene = SCENES[section.id]?.[current?.dataset.step ?? ""];
  see.hidden = divider.hidden = !scene;
  if (!scene) return showHost("app", "");
  const around = narrow.matches ? current : body;
  if (see.parentElement !== around) around.append(see);
  if ("show" in scene) showApp(scene);
  else if ("place" in scene) {
    showHost("place", PLACES[scene.place]);
    place ??= mountAgent(hosts.place, scene.place, {
      onOpen(what) {
        opened = true;
        showApp({ show: { file: what === "file" ? STORY.file : STORY.docsFile, split: true } });
        // What was pressed is gone: go on from what it opened.
        hosts.app.querySelector<HTMLElement>('[data-part="diff"]')?.focus({ preventScroll: true });
      },
    });
    place.show(scene.place);
  } else {
    showHost("drawing", NAMES[scene.draw] ?? "what you see");
    drawings ??= mountDrawings(hosts.drawing, {
      step: () => stepsOf(section)[step],
      agent: () => memory.agent,
      problem: () => ({ id: problem, solved: memory.solved.includes(problem) }),
      onSolved() {
        memory.solved = memory.solved.includes(problem)
          ? memory.solved.filter((id) => id !== problem)
          : [...memory.solved, problem];
        keep();
        drawProblems();
      },
    });
    drawings.show(scene);
  }
}

function drawRead() {
  for (const [id, link] of links) link.classList.toggle("is-read", memory.read.includes(id));
  byId("page-read").textContent = `${memory.read.length} of ${links.size} read`;
  drawPath();
}

function markRead() {
  if (memory.read.includes(section.id)) return;
  memory.read.push(section.id);
  keep();
  drawRead();
}

function setStep(next: number, focus = false) {
  const steps = stepsOf(section);
  step = Math.max(0, Math.min(steps.length - 1, next));
  steps.forEach((element, i) => {
    if (i === step) element.setAttribute("aria-current", "step");
    else element.removeAttribute("aria-current");
  });
  drawScene();
  if (focus) {
    steps[step]?.querySelector<HTMLElement>(".guide-step-button")?.focus({ preventScroll: true });
    steps[step]?.scrollIntoView({ block: "nearest" });
  }
  // Read once its last step was reached; a section without steps, once opened.
  if (step >= steps.length - 1) markRead();
}

function setFull(open: boolean) {
  const full = fullOf(section);
  const fold = foldOf(section);
  if (!full || !fold) return;
  // Folded, the browser's own search still finds its words, and opens it.
  if (open) full.removeAttribute("hidden");
  else full.setAttribute("hidden", "until-found");
  fold.setAttribute("aria-expanded", String(open));
  setFoldLabel(fold, open);
}

/** The button says what pressing it does; the chevron points the way the text goes. */
function setFoldLabel(fold: HTMLElement, open: boolean) {
  const label = fold.querySelector(".guide-fold-label");
  if (label) label.textContent = open ? "Hide full section" : "Show full section";
}

function open(next: HTMLElement) {
  section = next;
  for (const other of sections) other.hidden = other !== section;
  for (const link of all("a", contents).concat(all("a", path))) {
    if (link.getAttribute("href") === `#${section.id}`) link.setAttribute("aria-current", "true");
    else link.removeAttribute("aria-current");
  }
  links.get(section.id)?.scrollIntoView({ block: "nearest" });
  const title = section.querySelector("h2")?.textContent ?? "";
  document.title = `${title} · The ClueDiff guide`;
  byId("page-name-a").textContent = `${section.id}.md`;
  document.body.classList.toggle("is-start", section.id === FIRST);
  // Its full text is the list that its only step sends to.
  setFull(section.id === "troubleshooting");
  setStep(0);
}

/** A problem was pressed in the list: side B shows it, so the page stays at the top. */
let picked = false;

/**
 * Shows what the address names: a section, or a part of one. Unknown: the
 * first section. `first`: the page was just opened, so it starts there at
 * once and the focus stays where the browser puts it.
 */
function route(first = false) {
  const fromList = picked;
  picked = false;
  let id = location.hash.slice(1);
  try {
    id = decodeURIComponent(id);
  } catch {
    // Not a valid address: used as it is, and not found.
  }
  const named = id ? document.getElementById(id) : null;
  const next = named?.closest<HTMLElement>(".guide-section") ?? byId(FIRST);
  const other = named && isProblem(named.id) && named.id !== problem;
  if (other) problem = named.id;
  if (other || next !== section || section.hidden || !document.body.classList.contains("is-window")) open(next);
  document.body.classList.add("is-window");
  const part = named && named !== next && named.matches("h3, h4, h5, h6") ? named : null;
  if (part?.closest(".guide-full") || foundInFull(next)) setFull(true);
  if (part && !fromList) part.scrollIntoView({ block: "start", behavior: first ? "instant" : "auto" });
  else (narrow.matches ? document.documentElement : main).scrollTo({ top: 0, behavior: "instant" });
  drawProblems();
  if (fromList && !problems.hidden) {
    // The list was drawn again: the focus stays on what was pressed.
    problems.querySelector<HTMLElement>('[aria-current="true"]')?.focus({ preventScroll: true });
  } else if (!first) {
    const heading = (fromList ? null : part) ?? next.querySelector<HTMLElement>("h2");
    if (heading) {
      heading.tabIndex = -1;
      heading.focus({ preventScroll: true });
    }
  }
}

/* ---------- Finding a word ---------- */

/** The text as a reader types it: small letters, plain quotes, single spaces. */
const typed = (text: string) =>
  text.toLowerCase().replace(/[‘’]/g, "'").replace(/[“”]/g, '"').replace(/\s+/g, " ").trim();
const textOf = new Map(
  sections.map((of) => [of.id, { do: typed(of.querySelector(".guide-do")?.textContent ?? ""), all: typed(of.textContent ?? "") }]),
);
const has = (text: string) => typed(find.value).split(" ").every((word) => text.includes(word));
const found = (id: string) => has(textOf.get(id)?.all ?? "");
/** The words looked for are only in the section's full text. */
const foundInFull = (of: HTMLElement) => find.value.trim() !== "" && found(of.id) && !has(textOf.get(of.id)?.do ?? "");

function drawFound() {
  let count = 0;
  for (const [id, link] of links) {
    const hit = found(id);
    (link.parentElement as HTMLElement).hidden = !hit;
    if (hit) count++;
  }
  for (const group of all(".guide-groups > li", contents)) group.hidden = !group.querySelector("li:not([hidden])");
  byId("page-found").textContent =
    find.value.trim() === ""
      ? ""
      : count === 0
        ? "Nothing found. Try a word from the message or button you see."
        : `${count} of ${links.size} sections`;
}
find.addEventListener("input", () => {
  if (contents.hidden) showPanel("sections");
  drawFound();
});
find.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    find.value = "";
    drawFound();
  } else if (event.key === "Enter" && !event.isComposing && find.value.trim() !== "") {
    all("li:not([hidden]) > a", contents)[0]?.click();
  }
});
document.addEventListener("keydown", (event) => {
  if (event.key !== "/" || event.metaKey || event.ctrlKey || event.altKey) return;
  if ((event.target as Element).matches("input, textarea, select")) return;
  event.preventDefault();
  find.focus();
});

/* ---------- The controls the script adds to each section ---------- */

const button = (className: string) => {
  const element = document.createElement("button");
  element.type = "button";
  element.className = className;
  return element;
};

for (const [at, of] of sections.entries()) {
  const steps = stepsOf(of);
  const link = links.get(of.id);
  if (link && steps.length > 0) {
    const count = document.createElement("small");
    count.textContent = `+${steps.length}`;
    count.title = steps.length === 1 ? "1 step" : `${steps.length} steps`;
    link.append(count);
  }
  steps.forEach((element, i) => {
    const title = element.querySelector(".guide-step-title") as HTMLElement;
    const press = button("guide-step-button");
    press.append(...title.childNodes);
    title.append(press);
    const why = element.querySelector<HTMLElement>(".guide-why");
    if (why) {
      const dot = button("guide-dot");
      why.hidden = true;
      why.id = `page-why-${of.id}-${i + 1}`;
      dot.setAttribute("aria-label", why.querySelector("strong")?.textContent ?? "Why?");
      dot.setAttribute("aria-controls", why.id);
      dot.setAttribute("aria-expanded", "false");
      const source = document.createElement("small");
      source.textContent = "Written for this guide. In the app, your own agent answers.";
      why.append(source);
      title.after(dot);
    }
  });
  const next = sections[at + 1];
  const side = of.querySelector(".guide-do");
  if (next) {
    const more = document.createElement("a");
    more.className = "guide-next";
    more.href = `#${next.id}`;
    more.textContent = `Next: ${next.querySelector("h2")?.textContent}`;
    (side ?? of).append(more);
  }
  const full = fullOf(of);
  if (full) {
    const words = (full.textContent ?? "").trim().split(/\s+/).length;
    const fold = button("guide-fold");
    full.id = `page-full-${of.id}`;
    fold.setAttribute("aria-controls", full.id);
    const label = document.createElement("span");
    label.className = "guide-fold-label";
    const count = document.createElement("span");
    count.className = "guide-fold-count";
    count.textContent = `${words} more words`;
    const chevron = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    chevron.setAttribute("class", "guide-fold-chevron");
    chevron.setAttribute("viewBox", "0 0 16 16");
    chevron.setAttribute("aria-hidden", "true");
    const stroke = document.createElementNS("http://www.w3.org/2000/svg", "path");
    stroke.setAttribute("d", "M3 6l5 5 5-5");
    chevron.append(stroke);
    fold.append(chevron, label, count);
    setFoldLabel(fold, false);
    full.before(fold);
  }
}

body.addEventListener("click", (event) => {
  const target = event.target as Element;
  const element = target.closest<HTMLElement>(".guide-step");
  if (target.closest(".guide-fold")) {
    const closed = foldOf(section)?.getAttribute("aria-expanded") !== "true";
    setFull(closed);
    if (closed) foldOf(section)?.scrollIntoView({ block: "start" });
    return;
  }
  if (!element || target.closest("a, .guide-see, .guide-why")) return;
  const at = stepsOf(section).indexOf(element);
  const dot = target.closest(".guide-dot");
  if (at !== step || (opened && !dot)) setStep(at);
  if (dot) {
    const why = element.querySelector(".guide-why") as HTMLElement;
    why.hidden = !why.hidden;
    dot.setAttribute("aria-expanded", String(!why.hidden));
  }
});

// Only on a step: everywhere else the arrows scroll, as on any page.
body.addEventListener("keydown", (event) => {
  if (!(event.target as Element).matches(".guide-step-button")) return;
  const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!by) return;
  event.preventDefault();
  // From the step with the focus, which Tab reaches without choosing it.
  setStep(stepsOf(section).indexOf((event.target as Element).closest(".guide-step") as HTMLElement) + by, true);
});

body.addEventListener("beforematch", () => setFull(true));

/* ---------- The bar, the list and the line between A and B ---------- */

agentMenu.value = memory.agent;
agentMenu.addEventListener("change", () => {
  memory.agent = agentMenu.value as Agent;
  keep();
  drawPath();
  drawScene();
});

/** The panel next to the rail: the sections, the first ten minutes or the problems; one at a time, or none. */
const PANELS: Record<string, { panel: HTMLElement; icon: IconName; name: string }> = {
  sections: { panel: contents, icon: "files", name: "Sections" },
  path: { panel: path, icon: "history", name: "First ten minutes" },
  problems: { panel: problems, icon: "pull", name: "Problems" },
};
const railButton = (name: string) => byId<HTMLButtonElement>(`page-show-${name}`);

function showPanel(name: string | null) {
  for (const [key, { panel }] of Object.entries(PANELS)) {
    panel.hidden = key !== name;
    railButton(key).setAttribute("aria-expanded", String(key === name));
  }
  document.body.classList.toggle("is-list-closed", name === null);
}
for (const [key, { panel, icon: shape, name }] of Object.entries(PANELS)) {
  railButton(key).innerHTML = `${icon(shape, 20)}<span>${name}</span>`;
  railButton(key).addEventListener("click", () => showPanel(panel.hidden ? key : null));
  panel.addEventListener("click", (event) => {
    if (narrow.matches && (event.target as Element).closest("a, [data-problem]")) showPanel(null);
  });
}

/** First ten minutes: the quick start's steps, each leading to the section that goes on from it. */
function drawPath() {
  const steps = SCENES[FIRST];
  byId("page-path-steps").replaceChildren(
    ...Object.entries(steps).map(([title, scene]) => {
      const id = moreOf(scene, memory.agent) ?? FIRST;
      const row = document.createElement("li");
      const link = document.createElement("a");
      const small = document.createElement("small");
      const read = memory.read.includes(id);
      link.href = `#${id}`;
      link.classList.toggle("is-read", read);
      if (id === section.id) link.setAttribute("aria-current", "true");
      small.textContent = `${links.get(id)?.querySelector("span")?.textContent}${read ? " · read" : ""}`;
      link.append(title, small);
      row.append(link);
      return row;
    }),
  );
}

/** The problems still open, or the ones marked as solved. */
let solvedShown = false;
function drawProblems() {
  const solved = (heading: HTMLElement) => memory.solved.includes(heading.id);
  const closed = PROBLEMS.filter(solved).length;
  const tabs = { open: `Open ${PROBLEMS.length - closed}`, solved: `Solved ${closed}` };
  for (const [key, text] of Object.entries(tabs)) {
    const tab = byId(`page-problems-${key}`);
    tab.textContent = text;
    tab.setAttribute("aria-pressed", String((key === "solved") === solvedShown));
  }
  const shown = PROBLEMS.filter((heading) => solved(heading) === solvedShown);
  byId("page-problems-none").textContent =
    shown.length > 0 ? "" : solvedShown ? "Nothing here yet. Press “This fixed it” on a problem." : "All solved.";
  byId("page-problems-list").replaceChildren(
    ...shown.map((heading) => {
      const row = document.createElement("li");
      const pick = button("guide-problem");
      const small = document.createElement("small");
      let group = heading.previousElementSibling;
      while (group && !group.matches("h3")) group = group.previousElementSibling;
      small.textContent = group?.textContent ?? "";
      pick.dataset.problem = heading.id;
      if (section.id === "troubleshooting" && heading.id === problem) pick.setAttribute("aria-current", "true");
      pick.append(heading.textContent ?? "", small);
      row.append(pick);
      return row;
    }),
  );
}
problems.addEventListener("click", (event) => {
  const pressed = (event.target as Element).closest<HTMLElement>("button");
  if (!pressed) return;
  if (!pressed.dataset.problem) {
    solvedShown = pressed.id === "page-problems-solved";
    drawProblems();
    return;
  }
  picked = true;
  const before = location.hash;
  // Its own address, so it can be copied, and Back returns to the one before.
  location.hash = pressed.dataset.problem;
  if (location.hash === before) route();
});

function setShare(percent: number) {
  const most = Math.min(SHARE.max, (1 - LEAST_B / body.clientWidth) * 100);
  const share = Math.floor(Math.max(SHARE.min, Math.min(most, percent)));
  main.style.setProperty("--guide-share", `${share}%`);
  divider.setAttribute("aria-valuenow", String(share));
}
divider.addEventListener("pointerdown", (event) => {
  divider.setPointerCapture(event.pointerId);
  event.preventDefault();
});
divider.addEventListener("pointermove", (event) => {
  if (!divider.hasPointerCapture(event.pointerId)) return;
  const box = body.getBoundingClientRect();
  setShare(((event.clientX - box.left) / box.width) * 100);
});
divider.addEventListener("dblclick", () => setShare(SHARE.start));
divider.addEventListener("keydown", (event) => {
  const now = Number(divider.getAttribute("aria-valuenow"));
  const next = {
    ArrowLeft: now - 2,
    ArrowRight: now + 2,
    Home: SHARE.min,
    End: SHARE.max,
    Enter: SHARE.start,
  }[event.key];
  if (next === undefined) return;
  event.preventDefault();
  setShare(next);
});

/* ---------- Start ---------- */

for (const id of ["page-read", "page-bar", "page-rail", "page-names", "page-how"]) byId(id).hidden = false;
showPanel(narrow.matches ? null : "sections");
narrow.addEventListener("change", () => {
  showPanel(narrow.matches ? null : "sections");
  drawScene();
});
addEventListener("hashchange", () => route());
// The same address again: nothing changes in it, but the part may be folded or scrolled away.
document.addEventListener("click", (event) => {
  const link = (event.target as Element).closest<HTMLAnchorElement>('a[href^="#"]');
  if (link && link.hash === location.hash) route();
});
drawRead();
drawProblems();
route(true);
