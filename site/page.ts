/*
 * What moves on the product page (index.html): the line between A and B, the
 * working copies of the app (site/kit/) and the buttons that steer them. The
 * page's text is all in its HTML. How it fits together: docs/site.md.
 */
import { mountAgent, type Place } from "./kit/agents";
import { PULL_STORY, STORY } from "./kit/project";
import { mountWindow } from "./kit/window";

const byId = (id: string) => document.getElementById(id) as HTMLElement;
const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];
const onClick = (selector: string, run: (button: HTMLElement) => void) => {
  for (const button of all(selector)) button.addEventListener("click", () => run(button));
};
/** Marks the chosen one of a group of buttons. */
const press = (selector: string, chosen: (button: HTMLElement) => boolean) => {
  for (const button of all(selector)) button.setAttribute("aria-pressed", String(chosen(button)));
};

/* ---------- The line between A and B ---------- */

const START = 34;
const LEAST = 18;
const MOST = 50;
const grip = document.querySelector<HTMLElement>(".grip") as HTMLElement;
let cut = START;

function setCut(percent: number) {
  cut = Math.min(MOST, Math.max(LEAST, percent));
  document.documentElement.style.setProperty("--cut", String(cut));
  grip.setAttribute("aria-valuenow", String(Math.round(cut)));
}

grip.addEventListener("pointerdown", (event) => {
  if (event.button !== 0) return;
  grip.setPointerCapture(event.pointerId);
  event.preventDefault();
});
grip.addEventListener("pointermove", (event) => {
  if (!grip.hasPointerCapture(event.pointerId)) return;
  const page = byId("top").getBoundingClientRect();
  setCut(((event.clientX - page.left) / page.width) * 100);
});
grip.addEventListener("dblclick", () => setCut(START));
grip.addEventListener("keydown", (event) => {
  const to = { ArrowLeft: cut - 2, ArrowRight: cut + 2, Home: LEAST, End: MOST, Enter: START }[event.key];
  if (to === undefined) return;
  setCut(to);
  event.preventDefault();
});

/* ---------- The section on screen, in the rail ---------- */

const links = all(".rail a");
const sections = links.map((link) => byId((link.getAttribute("href") as string).slice(1)));

function markSection() {
  const current = sections.filter((section) => section.getBoundingClientRect().top < innerHeight * 0.45).pop();
  links.forEach((link, i) => {
    if (sections[i] === current) link.setAttribute("aria-current", "true");
    else link.removeAttribute("aria-current");
  });
}
addEventListener("scroll", markSection, { passive: true });
markSection();

/* ---------- The app ---------- */

const files = { view: "files", commit: null, file: STORY.file } as const;
const pull = { view: "pulls", pull: PULL_STORY.pull, pullCommit: null, pullFile: null } as const;

const app = mountWindow(byId("app-window"), { label: "ClueDiff, a working example with made-up code" });
let saving: ReturnType<typeof setTimeout> | undefined;
const scenes: Record<string, () => void> = {
  deleted: () => app.show({ ...files, file: STORY.deletedFile }),
  commit: () => app.show({ view: "history", commit: STORY.commit, file: STORY.commitFile }),
  pull: () => app.show(pull),
  live() {
    app.show(files);
    // A moment later, so the change is seen to happen.
    saving = setTimeout(() => app.agentSaves(), 500);
  },
  why() {
    app.show(files);
    app.select(STORY.lines);
    app.card("question");
  },
};
onClick("[data-show]", ({ dataset }) => {
  clearTimeout(saving);
  scenes[dataset.show as string]();
});

/* ---------- Ask why, step by step ---------- */

let where = "files";
const askWindow = byId("ask-window");
const inCard = (selector: string) => askWindow.querySelector<HTMLElement>(selector);

/** The step the window is at, from what its card shows. */
function shownStep(): number {
  if (inCard("textarea")) return 1;
  if (!inCard(".kit-asked")) return 0;
  return inCard(".kit-actions .kit-small")?.textContent?.startsWith("Copied") ? 3 : 2;
}

/** Presses a button of the window, if it is there. */
function use(action: string): boolean {
  const button = inCard(`[data-do="${action}"]`);
  button?.click();
  return button !== null;
}

function markStep(step: number) {
  for (const button of all("[data-step]")) {
    if (Number(button.dataset.step) === step) button.setAttribute("aria-current", "step");
    else button.removeAttribute("aria-current");
  }
}

const asking = mountWindow(askWindow, {
  label: "Ask why, a working example with made-up code",
  onEvent: () => markStep(shownStep()),
});
// Stop, Ask again and Refresh report nothing: after the window's own listener, look again.
askWindow.addEventListener("click", (event) => {
  if ((event.target as Element).closest("[data-do]")) markStep(shownStep());
});

/** Starts a step with the example's own lines and question. */
function sample(step: number) {
  if (where === "files") {
    asking.show(files);
    asking.select(STORY.lines);
  } else {
    asking.show({ ...pull, pullFile: PULL_STORY.file });
    asking.select(PULL_STORY.lines);
  }
  if (step === 1) asking.card("question");
  if (step === 2) asking.ask();
  if (step === 3) asking.card("answer");
  markStep(Math.min(step, 2));
  // Really copies: the card says if it worked, and then step 4 is marked.
  if (step === 3) use("copy");
}

/** Goes on from the visitor's own lines, question or answer, if there are any. */
function goTo(step: number) {
  const at = shownStep();
  const focused = document.activeElement as HTMLElement | null;
  if (step === 0) return sample(step);
  if (at === 0) {
    if (!use("open")) return sample(step);
    focused?.focus({ preventScroll: true });
    // Nothing to copy before there is an answer.
    if (step > 1) use("send");
  } else if (step === 1) {
    if (at > 1 && !use("again")) use("stop");
  } else if (at === 1) {
    use("send");
  } else if (step === 3) {
    use("copy");
  }
  if (step < 3) markStep(step);
}

// Without this script they do nothing, so the HTML has them disabled.
for (const button of all("[data-step]")) button.removeAttribute("disabled");
onClick("[data-step]", ({ dataset }) => goTo(Number(dataset.step)));
onClick("[data-where]", ({ dataset }) => {
  where = dataset.where as string;
  press("[data-where]", (button) => button.dataset.where === where);
  sample(1);
});

asking.select(STORY.lines);
asking.card("answer");
markStep(2);

/* ---------- Opened from an agent ---------- */

const PLACES: Record<Place, string> = {
  terminal: "your terminal",
  desktop: "the Claude desktop app",
  chatgpt: "the ChatGPT app",
  shell: "any terminal",
};
const result = byId("result");

function closeResult() {
  result.querySelector(".opened")?.remove();
  byId("wait").hidden = false;
  byId("opened").textContent = "";
}

const agent = mountAgent(byId("agent-window"), "terminal", {
  onOpen(what) {
    closeResult();
    const opened = document.createElement("div");
    opened.className = "opened";
    byId("wait").hidden = true;
    result.append(opened);
    const file = what === "file" ? STORY.file : STORY.docsFile;
    mountWindow(opened, {
      label: "ClueDiff, opened from your agent: an example",
      tabs: ["notes-retry"],
      start: { file, wrap: true },
    });
    byId("opened").textContent = `ClueDiff opened on side B, showing ${file}.`;
    // Where B is under A, it can be out of sight.
    const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    result.scrollIntoView({ block: "nearest", behavior: calm ? "instant" : "smooth" });
  },
});

onClick("[data-place]", ({ dataset }) => {
  const place = dataset.place as Place;
  agent.show(place);
  press("[data-place]", (button) => button.dataset.place === place);
  for (const way of all("[data-way]")) way.hidden = way.dataset.way !== place;
  byId("place-name").textContent = PLACES[place];
  closeResult();
});

/* ---------- The file that waits for Reload ---------- */

let reloaded = false;
byId("reload").addEventListener("click", () => {
  reloaded = !reloaded;
  byId("changed-code").textContent = `attempts: 3,\npause: ${reloaded ? 500 : 200},`;
  byId("changed-note").textContent = reloaded ? "You're reading the new version." : "This file changed since it was shown.";
  byId("reload").textContent = reloaded ? "Once more" : "Reload";
});
