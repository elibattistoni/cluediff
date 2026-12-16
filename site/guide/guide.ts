/*
 * The guide as a ClueDiff window (CD-443; docs/site.md, "The guide page").
 * The page already holds every section (index.html, render.mjs). This shows
 * one at a time: its steps as side A, what they look like in the app as
 * side B (scenes.ts), and its full text folded under them.
 *
 * Every address of the page keeps working, as installed apps link to them: a
 * section's opens it, and one inside the full text unfolds that too.
 */
import { icon } from "../kit/icons";
import { STORY } from "../kit/project";
import { type Agent, type AppWindow, mountWindow, type WindowState } from "../kit/window";
import { SCENES } from "./scenes";

/** The section shown at cluediff.com/guide/ itself. */
const FIRST = "quick-start";
/** Side A's share of the width, in percent: at the start, the least and the most. */
const SHARE = { start: 44, min: 30, max: 64 };

const byId = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const all = (selector: string, inside: ParentNode = document) => [...inside.querySelectorAll<HTMLElement>(selector)];

const main = byId("page-main");
const body = byId("page-body");
const see = byId("page-see");
const contents = byId("page-contents");
const showSections = byId<HTMLButtonElement>("page-show-sections");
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
  read: string[];
}
function kept(): Kept {
  const none: Kept = { agent: "claude", read: [] };
  try {
    const value = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Kept> | null;
    return {
      agent: value?.agent === "codex" ? "codex" : "claude",
      read: Array.isArray(value?.read) ? value.read.filter((id) => links.has(id)) : [],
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
let app: AppWindow | null = null;

const stepsOf = (of: HTMLElement) => all(".guide-step", of);
const fullOf = (of: HTMLElement) => of.querySelector<HTMLElement>(".guide-full");
const foldOf = (of: HTMLElement) => of.querySelector<HTMLButtonElement>(".guide-fold");

const START: Partial<WindowState> = {
  view: "files",
  file: STORY.file,
  commit: null,
  pullList: "open",
  pull: null,
  pullFile: null,
  pullCommit: null,
  // Side B is often too narrow for both halves of a diff with its lines whole.
  wrap: true,
  share: 50,
};

/** Side B: the current step's scene, next to the steps or, on a narrow page, inside the step. */
function drawScene() {
  const current = stepsOf(section)[step];
  const scene = SCENES[section.id]?.[current?.dataset.step ?? ""];
  see.hidden = divider.hidden = !scene;
  byId("page-name-b").textContent = scene ? "ClueDiff" : "";
  if (!scene) return;
  const place = narrow.matches ? current : body;
  if (see.parentElement !== place) place.append(see);
  app ??= mountWindow(byId("page-scene"), { label: "What you see in ClueDiff: a working example with made-up code" });
  app.show({ ...START, ...scene.show, agent: memory.agent });
  app.point(scene.point ?? null);
}

function drawRead() {
  for (const [id, link] of links) link.classList.toggle("is-read", memory.read.includes(id));
  byId("page-read").textContent = `${memory.read.length} of ${links.size} read`;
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
}

function open(next: HTMLElement) {
  section = next;
  for (const other of sections) other.hidden = other !== section;
  for (const [id, link] of links) {
    if (id === section.id) link.setAttribute("aria-current", "true");
    else link.removeAttribute("aria-current");
  }
  links.get(section.id)?.scrollIntoView({ block: "nearest" });
  const title = section.querySelector("h2")?.textContent ?? "";
  document.title = `${title} · The ClueDiff guide`;
  byId("page-name-a").textContent = `${section.id}.md`;
  document.body.classList.toggle("is-start", section.id === FIRST);
  setFull(false);
  setStep(0);
}

/**
 * Shows what the address names: a section, or a part of one. Unknown: the
 * first section. `first`: the page was just opened, so it starts there at
 * once and the focus stays where the browser puts it.
 */
function route(first = false) {
  let id = location.hash.slice(1);
  try {
    id = decodeURIComponent(id);
  } catch {
    // Not a valid address: used as it is, and not found.
  }
  const named = id ? document.getElementById(id) : null;
  const next = named?.closest<HTMLElement>(".guide-section") ?? byId(FIRST);
  if (next !== section || section.hidden || !document.body.classList.contains("is-window")) open(next);
  document.body.classList.add("is-window");
  const part = named && named !== next && named.matches("h3, h4, h5, h6") ? named : null;
  if (part?.closest(".guide-full")) setFull(true);
  if (part) part.scrollIntoView({ block: "start", behavior: first ? "instant" : "auto" });
  else (narrow.matches ? document.documentElement : main).scrollTo({ top: 0, behavior: "instant" });
  if (!first) {
    const heading = part ?? next.querySelector<HTMLElement>("h2");
    if (heading) {
      heading.tabIndex = -1;
      heading.focus({ preventScroll: true });
    }
  }
}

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
    fold.textContent = `The full text of this section: ${words} more words`;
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
  if (at !== step) setStep(at);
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
  setStep(step + by, true);
});

body.addEventListener("beforematch", () => setFull(true));

/* ---------- The bar, the list and the line between A and B ---------- */

agentMenu.value = memory.agent;
agentMenu.addEventListener("change", () => {
  memory.agent = agentMenu.value as Agent;
  keep();
  drawScene();
});

function setSections(open: boolean) {
  contents.hidden = !open;
  showSections.setAttribute("aria-expanded", String(open));
  document.body.classList.toggle("is-list-closed", !open);
}
showSections.innerHTML = `${icon("files", 20)}<span>Sections</span>`;
showSections.addEventListener("click", () => setSections(contents.hidden === true));
contents.addEventListener("click", (event) => {
  if (narrow.matches && (event.target as Element).closest("a")) setSections(false);
});

function setShare(percent: number) {
  const share = Math.round(Math.max(SHARE.min, Math.min(SHARE.max, percent)));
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

for (const id of ["page-read", "page-bar", "page-rail", "page-names"]) byId(id).hidden = false;
setSections(!narrow.matches);
narrow.addEventListener("change", () => {
  setSections(!narrow.matches);
  drawScene();
});
addEventListener("hashchange", () => route());
// The same address again: nothing changes in it, but the part may be folded or scrolled away.
document.addEventListener("click", (event) => {
  const link = (event.target as Element).closest<HTMLAnchorElement>('a[href^="#"]');
  if (link && link.hash === location.hash) route();
});
drawRead();
route(true);
