/*
 * What side B of the guide shows for each step (docs/site.md, "The guide
 * page"). The steps are written in docs/guide/*.md; here each one is found
 * by its title, so a step that is added, removed or renamed stops the build
 * until its scene is looked at too (`sceneProblems`, site/vite.config.ts).
 */
import type { Agent, WindowPart, WindowState } from "../kit/window.ts";
import type { Place } from "../kit/agents.ts";
import { PULL_STORY, STORY } from "../kit/project.ts";

/** The app's window, as it is at the start but for `show`. */
export interface AppScene {
  show: Partial<WindowState>;
  /** The part to outline. */
  point?: WindowPart;
  /** Selects the story's lines, or opens the card on them at this point. */
  ask?: "select" | "question" | "answer" | "copied";
  /** The agent saves its files again: after a moment, or at once when a part is outlined. */
  saves?: true;
}

/** What is sent with a question, in the order of docs/guide/what-ask-why-sends.md, "What". */
export const SENT = [
  ["Your question", "up to 2,000 characters"],
  ["The file's path", "its old one too, and what happened to it"],
  ["The lines you selected", "with their side and line numbers, up to 400 and 32 KiB"],
  ["The file's diff", "text from A and B, up to 48 KiB"],
  ["The file, or the part around your lines", "with its line numbers, up to 32 KiB"],
  ["B's commit message", "when B is a branch or a commit, up to 8 KiB"],
  ["The title and description", "instead, on a whole pull request, up to 1 KiB and 8 KiB"],
] as const;

/** Drawn for the guide (drawings.ts). What the guide's text already has, it takes from there. */
export type Drawing =
  /** What works offline, and what connects when. */
  | { draw: "network" }
  /** Where the ChatGPT app's setup is undone. */
  | { draw: "undo" }
  /** The disk image's window. */
  | { draw: "disk" }
  /** The start screen, with the git it uses marked or not. */
  | { draw: "home"; git?: true }
  /** Use with Claude Code / Codex…, at one of its steps. */
  | { draw: "panel"; at: 0 | 1 | 2; installed?: true }
  /** A code block of the guide: the `at`th one under a heading. Without `under`, the step's own last code. */
  | { draw: "code"; under?: string | Readonly<Record<Agent, string>>; at?: number }
  /** "Open this in ClueDiff", asked in words. */
  | { draw: "asked" }
  /** `SENT`, with some rows marked; `rest`: what is never sent; `to`: who gets it. */
  | { draw: "sent"; rows?: readonly number[]; mark?: "rest" | "to" }
  /** The table of keyboard shortcuts: the rows whose "place: keys" match. */
  | { draw: "keys"; rows: RegExp }
  /** A section's table, with one column marked: a number, or the chosen agent's. */
  | { draw: "table"; of: string; column: number | "agent" }
  /** One number or name, large. `big` is in the section's text too. */
  | { draw: "fact"; big: string; text: string }
  /** The problem picked in the list, with its fix. */
  | { draw: "problem" };

/** `more`: the section that goes on from a step of the quick start ("First ten minutes"). */
export type Scene = (AppScene | { place: Place } | Drawing) & { more?: string | Readonly<Record<Agent, string>> };

const PULL = { view: "pulls", pull: PULL_STORY.pull } as const;
const COMMIT = { view: "history", commit: STORY.commit, file: STORY.commitFile } as const;

export const SCENES: Readonly<Record<string, Readonly<Record<string, Scene>>>> = {
  "quick-start": {
    "Install ClueDiff": { draw: "disk", more: "install" },
    "Open the folder your agent works in": { draw: "home", more: "open-a-repository" },
    "Check A and B, above the diff": { show: {}, point: "bar", more: "compare" },
    "Go through the files": { show: {}, point: "panel", more: "files" },
    "Ask why": { show: {}, ask: "question", more: "ask-why" },
    "Let your agent open ClueDiff": { draw: "panel", at: 0, more: { claude: "claude-code", codex: "codex" } },
  },
  about: {
    "Think of A as before": { show: {}, point: "bar" },
    "Think of B as after": { show: { file: STORY.addedFile } },
    "Leave it open": { show: {}, saves: true },
    "Know what uses the network": { draw: "network" },
  },
  install: {
    "Download it, and open the disk image": { draw: "disk" },
    "Drag it to Applications": { draw: "disk" },
    "Open it, and choose Open": { draw: "home" },
    "Check git, at the bottom right": { draw: "home", git: true },
  },
  "open-a-repository": {
    "Pick a folder": { draw: "home" },
    "Keep a tab for each worktree": { show: {}, point: "tabs" },
    "Move between tabs": { draw: "keys", rows: /^(Tabs|Window):/ },
  },
  compare: {
    "Read the bar from left to right": { show: {}, point: "bar" },
    "Pick another worktree or branch": { show: { file: STORY.addedFile }, point: "bar" },
    "Opened by an agent? A is the split": { show: { view: "history", split: true }, point: "split" },
  },
  files: {
    "Read the symbols": { show: {}, point: "panel" },
    "Look at what's gone": { show: { file: STORY.deletedFile } },
    "Walk down with the arrow keys": { draw: "keys", rows: /^Files:/ },
    "Turn on All for the rest": { show: {}, point: "shown" },
  },
  diff: {
    "Compare the two sides": { show: {} },
    "Open the folded lines": { show: {}, point: "fold" },
    "Make room for one side": { show: { share: 30 } },
    "Wrap long lines": { show: { wrap: false }, point: "wrap" },
  },
  refresh: {
    "Keep reading while your agent works": { show: {}, saves: true },
    "Press Reload when you're ready": { show: {}, saves: true, point: "note" },
    "Or refresh everything": { show: {}, point: "refresh" },
  },
  history: {
    "Open History": { show: { view: "history" }, point: "history" },
    "Click a commit": { show: COMMIT },
    "Go back": { show: COMMIT, point: "back" },
  },
  "pull-requests": {
    "Sign in to GitHub once": { draw: "code", under: "pull-requests-what-it-needs" },
    "Pick one from the list": { show: { view: "pulls" } },
    "Read the Overview first": { show: PULL },
    "Then the files, or one commit": { show: { ...PULL, pullFile: PULL_STORY.file }, point: "commits" },
  },
  "ask-why": {
    "Select the lines": { show: {}, ask: "select" },
    "Keep the question, or type yours": { show: {}, ask: "question" },
    "Read the answer as a likely reason": { show: {}, ask: "answer" },
    "Copy it for your agent": { show: {}, ask: "copied" },
    "Do the same on a pull request": { show: { ...PULL, pullFile: PULL_STORY.file }, ask: "question" },
  },
  "what-ask-why-sends": {
    "Nothing leaves until you ask": { show: {}, ask: "question" },
    "See what always goes": { draw: "sent", rows: [0, 1, 2, 3, 4] },
    "See what depends on B": { draw: "sent", rows: [5, 6] },
    "See what never goes": { draw: "sent", mark: "rest" },
    "Know who gets it": { draw: "sent", mark: "to" },
  },
  "terminal-command": {
    "Open the panel": { draw: "panel", at: 0 },
    "Press Install command": { draw: "panel", at: 0 },
    "Run it": { place: "shell" },
  },
  "claude-code": {
    "Install the plugin": { draw: "panel", at: 1 },
    "Press the button, in a terminal": { place: "terminal" },
    "Click it, in the Claude desktop app": { place: "desktop" },
    "Or just ask": { draw: "asked" },
  },
  codex: {
    "Ask Codex": { draw: "asked" },
    "Run the command in Codex CLI": { place: "shell" },
    "Open one file, in the ChatGPT app": { place: "chatgpt" },
    "Open a chat's whole worktree": { draw: "code", under: "codex-open-the-whole-worktree-from-a-chat-in-the-chatgpt-app" },
  },
  "works-with": {
    "Find your agent's column": { draw: "table", of: "works-with", column: "agent" },
    "Using another agent?": { show: {}, ask: "copied" },
  },
  "keyboard-shortcuts": {
    "Move between tabs, and refresh": { draw: "keys", rows: /^(Tabs|Window|Comparison):/ },
    "Walk through the files": { draw: "keys", rows: /^Files:/ },
    "Ask without the mouse": { draw: "keys", rows: /^Ask why card:/ },
  },
  git: {
    "Look at the bottom right of the start screen": { draw: "home", git: true },
    "Pick another one": { draw: "home", git: true },
  },
  updating: {
    "Replace the app": { draw: "disk" },
    "Check where each plugin comes from": { draw: "code", under: { claude: "updating-claude-code", codex: "updating-codex" } },
    "Remove it, then install it again": { draw: "code", under: { claude: "updating-claude-code", codex: "updating-codex" }, at: 1 },
  },
  uninstalling: {
    "Remove the plugins": { draw: "code", under: { claude: "updating-claude-code", codex: "updating-codex" }, at: 1 },
    "Undo the ChatGPT app's setup": { draw: "undo" },
    "Remove the command": { draw: "panel", at: 0, installed: true },
    "Move the app to the Trash": { draw: "code" },
  },
  troubleshooting: { "Find your message": { draw: "problem" } },
  "features-by-system": {
    "The Mac comes first": { draw: "table", of: "features-by-system", column: 1 },
    "On Linux, not yet": { draw: "table", of: "features-by-system", column: 2 },
  },
  limits: {
    "Check your system": { draw: "fact", big: "macOS", text: "On Apple Silicon (M1 or later), with git 2.45 or newer." },
    "Expect big files to be skipped": {
      draw: "fact",
      big: "5 MiB",
      text: "A larger file shows its size, with the note “too large to show”.",
    },
    "Give a huge repository a moment": {
      draw: "fact",
      big: "4.4 seconds",
      text: "The slowest first comparison measured, with the files already read once by macOS. The first read off the disk wasn't measured.",
    },
  },
};

/** The section a step of the quick start goes on in. */
export const moreOf = (scene: Scene, agent: Agent): string | undefined =>
  typeof scene.more === "object" ? scene.more[agent] : scene.more;

/** Where the guide's steps (by section, from render.mjs) and the scenes differ. */
export function sceneProblems(steps: Readonly<Record<string, readonly string[]>>, scenes = SCENES): string[] {
  const problems: string[] = [];
  for (const [section, titles] of Object.entries(steps)) {
    for (const title of titles) {
      if (!scenes[section]?.[title]) problems.push(`${section}.md: the step "${title}" has no scene in site/guide/scenes.ts`);
    }
  }
  for (const [section, byTitle] of Object.entries(scenes)) {
    for (const title of Object.keys(byTitle)) {
      if (!steps[section]?.includes(title)) problems.push(`site/guide/scenes.ts: ${section}.md has no step "${title}"`);
    }
  }
  return problems;
}
