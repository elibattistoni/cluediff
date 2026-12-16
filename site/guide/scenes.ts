/*
 * What side B of the guide shows for each step (docs/site.md, "The guide
 * page"). The steps are written in docs/guide/*.md; here each one is found
 * by its title, so a step that is added, removed or renamed stops the build
 * until its scene is looked at too (`sceneProblems`, site/vite.config.ts).
 */
import { STORY } from "../kit/project.ts";
import type { WindowPart, WindowState } from "../kit/window.ts";

/** The app's window, as it is at the start but for `show`, with one part outlined. */
export interface Scene {
  show: Partial<WindowState>;
  point?: WindowPart;
}

export const SCENES: Readonly<Record<string, Readonly<Record<string, Scene>>>> = {
  compare: {
    "Read the bar from left to right": { show: {}, point: "bar" },
    "Pick another worktree or branch": { show: { file: STORY.addedFile }, point: "bar" },
    "Opened by an agent? A is the split": { show: { view: "history" }, point: "split" },
  },
};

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
