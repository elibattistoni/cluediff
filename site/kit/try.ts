/* The development page for site/kit/ (index.html here): every state, one button each. Not published. */
import { mountAgent, type Place } from "./agents";
import { PULL_STORY, STORY } from "./project";
import { mountWindow } from "./window";

const byId = (id: string) => document.getElementById(id) as HTMLElement;
const app = mountWindow(byId("window"), { onEvent: (event) => console.info("kit:", event) });
const agent = mountAgent(byId("agent"), "terminal", {
  onOpen: (what) => app.show({ view: "files", commit: null, file: what === "file" ? STORY.file : STORY.docsFile }),
});

const files = { view: "files", commit: null, file: STORY.file } as const;
const pull = { view: "pulls", pull: PULL_STORY.pull, pullCommit: null, pullFile: null } as const;
const steps: Record<string, () => void> = {
  start: () => app.show(files),
  "added file": () => app.show({ ...files, file: STORY.addedFile }),
  "deleted file": () => app.show({ ...files, file: STORY.deletedFile }),
  history: () => app.show({ view: "history", commit: null }),
  commit: () => app.show({ view: "history", commit: STORY.commit, file: STORY.commitFile }),
  pulls: () => app.show({ ...pull, pull: null }),
  "one pull": () => app.show(pull),
  "agent saves": () => {
    app.show(files);
    app.agentSaves();
  },
  select: () => {
    app.show(files);
    app.select(STORY.lines);
  },
  question: () => {
    steps.select();
    app.card("question");
  },
  ask: () => {
    steps.select();
    app.ask();
  },
  answer: () => {
    steps.select();
    app.card("answer");
  },
  copied: () => {
    steps.select();
    app.card("copied");
  },
  "pull answer": () => {
    app.show({ ...pull, pullFile: PULL_STORY.file });
    app.select(PULL_STORY.lines);
    app.card("answer");
  },
  "point at the bar": () => app.point("bar"),
};

function buttons(host: HTMLElement, all: Record<string, () => void>) {
  for (const [name, run] of Object.entries(all)) {
    const button = document.createElement("button");
    button.textContent = name;
    button.addEventListener("click", run);
    host.append(button, " ");
  }
}

buttons(byId("steps"), steps);
const places: Place[] = ["terminal", "desktop", "chatgpt", "shell"];
buttons(byId("places"), Object.fromEntries(places.map((place) => [place, () => agent.show(place)])));
