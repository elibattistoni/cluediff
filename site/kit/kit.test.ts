/**
 * The working copy of the app (site/kit/): its made-up project makes sense,
 * it looks like the app where it says so, and it keeps to the pages' policy.
 * How it behaves is checked in a browser (docs/site.md).
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { AGENTS, agentWithModel } from "../../src/ask";
import { icon, ICON_NAMES, SITE_ONLY } from "./icons";
import {
  BASE,
  FILES,
  FILES_SAVED_AGAIN,
  HISTORY,
  MARK,
  parseDiff,
  PULL_STORY,
  PULLS,
  type SampleFile,
  STORY,
} from "./project";
import { code, escape, paragraphs, plain } from "./text";
import { blocks, sentNote } from "./window";

const read = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

const everyFile: SampleFile[] = [
  ...FILES,
  ...FILES_SAVED_AGAIN,
  ...[...HISTORY, ...PULLS.flatMap((p) => p.commits)].flatMap((c) => c.files),
  ...PULLS.flatMap((p) => p.files),
];

/** One side of a file as text lines. */
const side = (file: SampleFile, name: "a" | "b") =>
  file.rows.flatMap((row) => (row[name] === null ? [] : [plain(row[name] as string)]));

describe("the made-up project", () => {
  it("puts removed lines next to the added ones after them", () => {
    expect(parseDiff("\n same\n-old\n+new\n+more\n\n")).toEqual([
      { a: "same", b: "same", changed: false },
      { a: "old", b: "new", changed: true },
      { a: null, b: "more", changed: true },
      { a: "", b: "", changed: false },
    ]);
    expect(() => parseDiff("no sign")).toThrow("starts with");
  });

  it.each(everyFile.map((f) => [f.path, f] as const))("%s: its kind, sides and examples fit its lines", (_path, f) => {
    expect(side(f, "a").length === 0).toBe(f.kind === "added");
    expect(side(f, "b").length === 0).toBe(f.kind === "deleted");
    expect(f.added + f.removed).toBeGreaterThan(0);
    for (const { a, b } of f.rows) {
      for (const line of [a, b]) expect(((line ?? "").split(MARK).length - 1) % 2).toBe(0);
    }
    for (const e of f.examples) {
      expect(e.from).toBeLessThanOrEqual(e.to);
      const changed = blocks({ ...f, examples: [] })
        .flatMap((block) => ("folded" in block ? [] : block.lines))
        .filter((line) => line.changed)
        .map((line) => (e.side === "a" ? line.na : line.nb));
      for (let n = e.from; n <= e.to; n++) expect(changed).toContain(n);
    }
  });

  it("the places the page and the guide point at are there", () => {
    const push = FILES.find((f) => f.path === STORY.file) as SampleFile;
    expect(push.examples).toContainEqual(expect.objectContaining(STORY.lines));
    expect(side(push, "b")[STORY.lines.from - 1]).toContain("await retry(");
    expect(side(push, "b")[STORY.lines.to - 1].trim()).toBe("});");
    expect(FILES.find((f) => f.path === STORY.addedFile)?.kind).toBe("added");
    expect(FILES.find((f) => f.path === STORY.deletedFile)?.kind).toBe("deleted");
    expect(FILES.some((f) => f.path === STORY.docsFile)).toBe(true);
    expect(HISTORY.find((c) => c.id === STORY.commit)?.files[0].path).toBe(STORY.commitFile);

    const pull = PULLS.find((p) => p.number === PULL_STORY.pull);
    const file = pull?.files.find((f) => f.path === PULL_STORY.file);
    expect(file?.examples).toContainEqual(expect.objectContaining(PULL_STORY.lines));
    expect(file?.examples[0].commitAnswer).toBeDefined();
  });

  it("the code does what the story says: 3 tries, then the last answer", async () => {
    // The sample's own `retry`, without its types: a page about reading code
    // carefully can't show code that doesn't work.
    const source = side(FILES.find((f) => f.path === STORY.addedFile) as SampleFile, "b")
      .join("\n")
      .replace("export ", "")
      .replace("retry(\n  send: () => Promise<Response>,", "retry(send,")
      .replace("): Promise<Response> {", ") {")
      .replace("(ms: number)", "(ms)");
    const retry = new Function(`${source}\nreturn retry;`)() as (
      send: () => Promise<{ ok: boolean; n: number }>,
      options: { pause: number },
    ) => Promise<{ ok: boolean; n: number }>;
    const server = (failures: number) => {
      let n = 0;
      return async () => ({ ok: ++n > failures, n });
    };
    expect(await retry(server(0), { pause: 0 })).toEqual({ ok: true, n: 1 });
    expect(await retry(server(2), { pause: 0 })).toEqual({ ok: true, n: 3 });
    expect(await retry(server(9), { pause: 0 })).toEqual({ ok: false, n: 3 });
  });

  it("the agent's commits lead back to main, and a pull request's commits hold its files", () => {
    for (const [i, c] of HISTORY.slice(0, -1).entries()) expect(c.parent).toBe(HISTORY[i + 1].id);
    expect(HISTORY.find((c) => c.split)?.id).toBe(BASE.id);
    for (const p of PULLS) {
      const inCommits = p.commits.flatMap((c) => c.files.map((f) => f.path));
      expect(inCommits.sort()).toEqual(p.files.map((f) => f.path).sort());
    }
  });

  it("the agent saves one more file and changes the open one", () => {
    expect(FILES_SAVED_AGAIN).toHaveLength(FILES.length + 1);
    const before = FILES.find((f) => f.path === STORY.file) as SampleFile;
    const after = FILES_SAVED_AGAIN.find((f) => f.path === STORY.file) as SampleFile;
    expect(side(after, "a")).toEqual(side(before, "a"));
    expect(side(after, "b")).not.toEqual(side(before, "b"));
  });
});

describe("the diff", () => {
  it("folds long unchanged runs, 3 lines from a change, and loses no line", () => {
    const push = FILES.find((f) => f.path === STORY.file) as SampleFile;
    const all = blocks(push);
    const folds = all.filter((block) => "folded" in block);
    expect(folds).toHaveLength(1);
    expect(all.flatMap((block) => ("folded" in block ? block.folded : block.lines))).toHaveLength(push.rows.length);
  });

  it("never lets text become HTML", () => {
    expect(escape('<img src="x" onerror=1>&')).toBe("&lt;img src=&quot;x&quot; onerror=1&gt;&amp;");
    expect(paragraphs("a `<b>` c\n\nd")).toBe("<p>a <code>&lt;b&gt;</code> c</p><p>d</p>");
    expect(code('if (a < b) go("<i>");', "x.ts")).not.toMatch(/<(i|b)>/);
  });

  it("colours the code and marks its changed words", () => {
    expect(code(`const n = "${MARK}24${MARK}"; // why`, "x.ts")).toBe(
      '<span class="kit-keyword">const</span> n = <span class="kit-string">&quot;<mark>24</mark>&quot;</span>; <span class="kit-comment">// why</span>',
    );
  });
});

describe("as in the app", () => {
  it.each(ICON_NAMES.filter((name) => !SITE_ONLY.includes(name)))("the icon %s is the app's", (name) => {
    const app = read("../../src/ui/icons.tsx").replace(/\s+\/>/g, "/>");
    const shapes = [...icon(name).matchAll(/<(?:path|circle|line|rect)[^>]*\/>/g)].map(([shape]) => shape);
    expect(shapes.length).toBeGreaterThan(0);
    for (const shape of shapes) expect(app).toContain(shape);
  });

  it("the card names everything an ask sends, and the same agents", () => {
    for (const agent of AGENTS) {
      for (const about of ["worktree", "commit", "pull"] as const) {
        const note = sentNote(about, agent);
        for (const part of ["your question", "these lines", "the file", "its path", "its diff", agentWithModel(agent)]) {
          expect(note).toContain(part);
        }
      }
      expect(sentNote("commit", agent)).toContain("commit message");
      expect(sentNote("pull", agent)).toContain("title and description");
    }
  });
});

describe("the pages' policy", () => {
  // `style-src 'self'` refuses a style attribute, without an error the visitor would see.
  it.each(["window.ts", "agents.ts", "icons.ts", "text.ts"])("%s adds no inline style or handler", (name) => {
    const source = read(`./${name}`).replace(/^\s*\*.*$/gm, "");
    expect(source).not.toMatch(/\sstyle=/);
    expect(source).not.toMatch(/\son[a-z]+="/);
  });
});
