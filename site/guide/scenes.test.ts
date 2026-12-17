/**
 * What side B shows for each step of the guide (scenes.ts, CD-443), against
 * the real docs/guide/: the drawings take text from the page by address, and
 * repeat a few of its numbers. That each step has a scene is checked by the
 * build itself (render.test.ts); how they look and work, in a browser
 * (docs/site.md).
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { Agent } from "../kit/window";
import { UNDO, usesKeys } from "./drawings";
// @ts-expect-error a JavaScript module without types
import { loadGuide } from "./render.mjs";
import { type Drawing, moreOf, SCENES, type Scene, SENT } from "./scenes";

const AGENTS: Agent[] = ["claude", "codex"];
const html = (loadGuide(fileURLToPath(new URL("../../docs/guide/", import.meta.url))) as { sections: string }).sections;

/** Each section's HTML, by its address. */
const sections = new Map(
  html
    .split(/(?=<section class="guide-section" id=")/)
    .slice(1)
    .map((section) => [/ id="([^"]+)"/.exec(section)?.[1] ?? "", section]),
);
const sectionOf = (id: string) => sections.get(id) ?? "";
const fullOf = (id: string) => sectionOf(id).split('<div class="guide-full">')[1] ?? "";

/** What a reader sees of a piece of HTML. */
const text = (piece: string) =>
  piece
    .replace(/<[^>]+>/g, "")
    .replace(/&#39;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ")
    .trim();

/** What follows the heading with this address, up to the next one of its level or higher. */
function under(id: string): string {
  const heading = new RegExp(`<h([2-6]) id="${id}">`).exec(html);
  if (!heading) return "";
  const rest = html.slice(heading.index + heading[0].length);
  const end = rest.search(new RegExp(`<h[2-${heading[1]}][ >]|</section>`));
  return rest.slice(0, end);
}

/** The cells of the first table in a section's full text, row by row. */
const table = (id: string) =>
  (/<table>[\s\S]*?<\/table>/.exec(fullOf(id))?.[0] ?? "")
    .split("<tr>")
    .slice(1)
    .map((row) => row.split(/<t[hd][^>]*>/).slice(1).map(text));

const scenes = Object.entries(SCENES).flatMap(([section, steps]) =>
  Object.entries(steps).map(([title, scene]) => ({ section, title, scene })),
);
type Drawn<Name extends Drawing["draw"]> = { section: string; title: string; scene: Scene & Extract<Drawing, { draw: Name }> };
const drawn = <Name extends Drawing["draw"]>(name: Name) =>
  scenes.filter(({ scene }) => "draw" in scene && scene.draw === name) as Drawn<Name>[];

describe("the scenes and the guide's text", () => {
  it("send each step of the quick start on to a section, and no other step", () => {
    for (const { section, title, scene } of scenes) {
      for (const agent of AGENTS) {
        const more = moreOf(scene, agent);
        if (section === "quick-start") expect(sections.has(more ?? ""), `${title}: ${more}`).toBe(true);
        else expect(more, title).toBeUndefined();
      }
    }
  });

  it("find the code they show", () => {
    expect(drawn("code").length).toBeGreaterThan(0);
    for (const { section, title, scene } of drawn("code")) {
      if (scene.under === undefined) {
        const step = sectionOf(section).split(`data-step="${title}"`)[1]?.split("</li>")[0] ?? "";
        expect(step, title).toContain("<code>");
        continue;
      }
      for (const agent of AGENTS) {
        const from = typeof scene.under === "object" ? scene.under[agent] : scene.under;
        expect(under(from).split("<pre").length - 1, `${title}: code blocks under #${from}`).toBeGreaterThan(scene.at ?? 0);
      }
    }
  });

  it("show each agent its own commands", () => {
    for (const { title, scene } of drawn("code")) {
      if (typeof scene.under !== "object") continue;
      const code = (agent: Agent) => text(under((scene.under as Record<Agent, string>)[agent]).split("<pre")[(scene.at ?? 0) + 1] ?? "");
      expect(code("claude"), title).toContain("claude plugin");
      expect(code("codex"), title).toContain("codex plugin");
    }
  });

  it("mark the column they mean", () => {
    expect(table("works-with")[0].slice(1, 3)).toEqual(["Claude Code", "Codex"]);
    expect(table("features-by-system")[0].slice(1, 3)).toEqual(["macOS", "Linux"]);
    for (const { scene } of drawn("table")) expect(["works-with", "features-by-system"]).toContain(scene.of);
  });

  it("find the shortcuts they list", () => {
    const rows = table("keyboard-shortcuts").slice(1);
    expect(rows.length).toBeGreaterThan(20);
    for (const { title, scene } of drawn("keys")) {
      expect(rows.filter(([where, keys]) => scene.rows.test(`${where}: ${keys}`)).length, title).toBeGreaterThan(1);
    }
  });

  it("repeat the numbers of what Ask why sends", () => {
    const what = text(under("what-ask-why-sends-what"));
    const numbers = SENT.flatMap(([, note]) => note.match(/\d[\d,]*(?: KiB)?/g) ?? []);
    expect(numbers).toEqual(["2,000", "400", "32 KiB", "48 KiB", "32 KiB", "8 KiB", "1 KiB", "8 KiB"]);
    for (const number of numbers) expect(what).toContain(number);
  });

  it("undo the ChatGPT app's setup where the guide says", () => {
    const full = text(fullOf("uninstalling")).toLowerCase();
    for (const [what, where] of UNDO) {
      expect(full).toContain(what.toLowerCase());
      for (const word of where.split(" ")) expect(full).toContain(word.toLowerCase());
    }
  });

  it("repeat the limits as the guide gives them", () => {
    for (const { section, scene } of drawn("fact")) {
      const full = text(fullOf(section));
      expect(full).toContain(scene.big);
      for (const number of scene.text.match(/\d+(?:\.\d+)?/g) ?? []) expect(text(html)).toContain(number);
    }
  });
});

describe("a pressed key", () => {
  it.each([
    ["⌘1 to ⌘8", "⌘3", true],
    ["⌘1 to ⌘8", "⌘9", false],
    ["Ctrl+Tab, Ctrl+Shift+Tab", "Ctrl+Shift+Tab", true],
    ["⌘⇧], ⌘⇧[", "⌘⇧]", true],
    ["Delete or Backspace", "Backspace", true],
    ["Enter (or a double-click)", "Enter", true],
    ["Enter, Space", "Space", true],
    ["⌘⇧W", "⌘W", false],
    ["Shift+Enter", "Enter", false],
  ])("in the row %s: %s → %s", (row, keys, expected) => {
    expect(usesKeys(row, keys)).toBe(expected);
  });
});
