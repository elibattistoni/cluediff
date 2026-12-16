/**
 * The guide's page (site/guide/render.mjs, CD-413): GitHub's heading
 * addresses, links between files turned into links within the page, and
 * the problems that stop the build. The real docs/guide/ is built too.
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
// @ts-expect-error type error without @types/node package
import { tmpdir } from "node:os";
// @ts-expect-error type error without @types/node package
import { join } from "node:path";
// @ts-expect-error type error without @types/node package
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { GUIDE_SECTIONS } from "../../src/guide";
// @ts-expect-error a JavaScript module without types
import { loadGuide, readOutline, renderGuide, slug } from "./render.mjs";
import { sceneProblems } from "./scenes";

type Guide = { contents: string; sections: string; ids: string[]; steps: Record<string, string[]> };
const build = renderGuide as (readme: string, files: Record<string, string>, images?: unknown) => Guide;

/** A README with the given sections (anchor, title, and a group unless it is "Start") and old anchors. */
function readme(sections: [string, string, string?][], old: [string, string][] = []): string {
  return [
    "# Guide",
    "",
    "## The sections",
    "",
    "| # | Anchor | Title | Group | What it covers | From |",
    "| --- | --- | --- | --- | --- | --- |",
    ...sections.map(([anchor, title, group = "Start"], i) => `| ${i + 1} | \`${anchor}\` | ${title} | ${group} | Things \\| more | README |`),
    "",
    "### Old anchors",
    "",
    "| Old anchor | Now in |",
    "| --- | --- |",
    ...old.map(([from, to]) => `| \`${from}\` | \`${to}\` |`),
    "",
  ].join("\n");
}

const twoSections = readme([
  ["about", "What it does"],
  ["codex", "Use with Codex"],
]);

describe("slug", () => {
  it.each([
    ["Install", "install"],
    ["Open with → ClueDiff, in the ChatGPT app", "open-with--cluediff-in-the-chatgpt-app"],
    ["Changed | All", "changed--all"],
    ['Why it says "Preview"', "why-it-says-preview"],
    ["The cluediff command", "the-cluediff-command"],
    ["git_dir and HEAD", "git_dir-and-head"],
    ["Ask why", "ask-why"],
  ])("%s → %s, as on GitHub", (text, expected) => {
    expect(slug(text)).toBe(expected);
  });
});

describe("readOutline", () => {
  it("reads the sections and the old anchors from README's tables", () => {
    const outline = readOutline(readme([["about", "What it does"]], [["old-about", "about"]]));
    expect(outline).toEqual({
      sections: [{ anchor: "about", title: "What it does", group: "Start" }],
      oldAnchors: [{ old: "old-about", now: "about" }],
    });
  });
});

describe("renderGuide", () => {
  const files = {
    "about.md": "# What it does\n\nSee [Codex](codex.md), [its plugin](codex.md#ask-codex) and [below](#more).\n\n## More\n\nText.\n",
    "codex.md":
      "# Use with Codex\n\n## Ask Codex\n\nBack to [the start](about.md#what-it-does).\n\n## Open with → ClueDiff, in the app\n\n### Steps\n\n" +
      "Run `cluediff <path>`:\n\n```sh\ncluediff \"$PWD\"\n```\n\n| Key | Does |\n| --- | --- |\n| ⌘R | Refresh |\n",
  };

  it("puts the sections in README's order, at their anchors, one heading level down", () => {
    const guide = build(twoSections, files);
    expect(guide.sections.indexOf('id="about"')).toBeLessThan(guide.sections.indexOf('id="codex"'));
    expect(guide.sections).toContain('<section class="guide-section" id="about">\n<h2>What it does</h2>');
    expect(guide.sections).toContain('<h3 id="about-more">More</h3>');
    expect(guide.sections).toContain('<h4 id="codex-steps">Steps</h4>');
    expect(guide.contents).toBe(
      '<li>\n<p class="guide-group">Start</p>\n<ol>\n' +
        '<li><a href="#about"><span>What it does</span></a></li>\n<li><a href="#codex"><span>Use with Codex</span></a></li>\n' +
        "</ol>\n</li>",
    );
  });

  it("lists the sections under their groups, in README's order", () => {
    const guide = build(
      readme([
        ["about", "What it does", "Start"],
        ["codex", "Use with Codex", "Agents & more"],
      ]),
      files,
    );
    expect([...guide.contents.matchAll(/guide-group">([^<]*)<|href="#([^"]*)"/g)].map((m) => m[1] ?? m[2])).toEqual([
      "Start",
      "about",
      "Agents &amp; more",
      "codex",
    ]);
  });

  it("stops on a row of the table with a cell missing", () => {
    const noGroup = twoSections.replace("| What it does | Start |", "| What it does |");
    expect(() => readOutline(noGroup)).toThrow("about's row has 5 cells, not 6");
    const cut = twoSections.replace(/(\| What it does \|).*/, "$1");
    expect(() => readOutline(cut)).toThrow("about's row has 3 cells, not 6");
  });

  it("stops on a section without a group, or apart from its group", () => {
    const none = readme([["about", "What it does", ""]]);
    expect(() => build(none, { "about.md": "# What it does\n" })).toThrow("gives the section about no group");
    const apart = readme([
      ["a", "A", "Start"],
      ["b", "B", "More"],
      ["c", "C", "Start"],
    ]);
    expect(() => build(apart, { "a.md": "# A\n", "b.md": "# B\n", "c.md": "# C\n" })).toThrow(
      'c is apart from the other sections of "Start"',
    );
  });

  it("gives each part its section's anchor and GitHub's address", () => {
    expect(build(twoSections, files).ids).toEqual([
      "about",
      "about-more",
      "codex",
      "codex-ask-codex",
      "codex-open-with--cluediff-in-the-app",
      "codex-steps",
    ]);
  });

  it("turns links between files into links within the page", () => {
    const { sections } = build(twoSections, files);
    expect(sections).toContain('<a href="#codex">Codex</a>');
    expect(sections).toContain('<a href="#codex-ask-codex">its plugin</a>');
    expect(sections).toContain('<a href="#about-more">below</a>');
    // A link to a file's title is a link to its section.
    expect(sections).toContain('<a href="#about">the start</a>');
  });

  it("keeps code as text, and lets wide tables and code scroll in a box the keyboard reaches", () => {
    const { sections } = build(twoSections, files);
    expect(sections).toContain("<code>cluediff &lt;path&gt;</code>");
    expect(sections).toContain('<pre tabindex="0"><code class="language-sh">cluediff &quot;$PWD&quot;');
    expect(sections).toContain('<div class="guide-scroll" role="region" tabindex="0" aria-label="Table: Use with Codex">');
  });

  it("numbers a second equal heading as GitHub does", () => {
    const guide = build(readme([["about", "What it does"]]), {
      "about.md": "# What it does\n\n## Parts\n\n## Parts\n\n[second](#parts-1)\n",
    });
    expect(guide.ids).toEqual(["about", "about-parts", "about-parts-1"]);
    expect(guide.sections).toContain('<a href="#about-parts-1">second</a>');
  });

  it("skips an address a heading already took, as GitHub does", () => {
    const guide = build(readme([["about", "What it does"]]), {
      "about.md": "# What it does\n\n## Parts\n\n## Parts-1\n\n## Parts\n\n[third](#parts-2)\n",
    });
    expect(guide.ids).toEqual(["about", "about-parts", "about-parts-1", "about-parts-2"]);
    expect(guide.sections).toContain('<a href="#about-parts-2">third</a>');
  });

  it("gives a heading inside a quote or a list its address", () => {
    const guide = build(readme([["about", "What it does"]]), {
      "about.md": "# What it does\n\n> ## Quoted\n\n- ### Listed\n\n[q](#quoted) [l](#listed)\n",
    });
    expect(guide.ids).toEqual(["about", "about-quoted", "about-listed"]);
    expect(guide.sections).toContain('<h3 id="about-quoted">Quoted</h3>');
    expect(guide.sections).toContain('<h4 id="about-listed">Listed</h4>');
    expect(guide.sections).not.toContain("undefined");
  });

  it("escapes a link's address, title and a picture's alt text once", () => {
    const guide = build(readme([["about", "What it does"]]), {
      "about.md":
        '# What it does\n\n[q](https://example.com/?a=1&amp;b=2 "A &amp; B") and [README](https://github.com/o/r/blob/main/README.md)\n\n' +
        "![The *Ask why* card, `Esc` &amp; more](images/ask.png)\n",
    });
    expect(guide.sections).toContain('<a href="https://example.com/?a=1&amp;b=2" title="A &amp; B">q</a>');
    expect(guide.sections).toContain('<a href="https://github.com/o/r/blob/main/README.md">README</a>');
    expect(guide.sections).toContain('alt="The Ask why card, Esc &amp; more"');
  });

  it("leaves entities as written for the browser, and escapes a bare &", () => {
    const guide = build(readme([["about", "What it does"]]), {
      "about.md":
        '# What it does\n\n[a](https://example.com/?a=1&#38;b=2 "Caf&eacute;") [b](https://example.com/?a=1&b=2)\n\n' +
        "![Tom & Jerry](images/a.png)\n",
    });
    expect(guide.sections).toContain('<a href="https://example.com/?a=1&#38;b=2" title="Caf&eacute;">a</a>');
    expect(guide.sections).toContain('<a href="https://example.com/?a=1&amp;b=2">b</a>');
    expect(guide.sections).toContain('alt="Tom &amp; Jerry"');
  });

  it("finds pictures in the guide's folder with no options given", () => {
    const dir = mkdtempSync(join(tmpdir(), "guide-"));
    try {
      mkdirSync(join(dir, "images"));
      writeFileSync(join(dir, "images", "about-window.png"), "");
      writeFileSync(join(dir, "README.md"), readme([["about", "What it does"]]));
      writeFileSync(join(dir, "about.md"), "# What it does\n\n![The window](images/about-window.png)\n");
      const guide = (loadGuide as (dir: string) => Guide)(dir);
      expect(guide.sections).toContain('<img src="images/about-window.png" alt="The window"');
      writeFileSync(join(dir, "about.md"), "# What it does\n\n![The window](images/none.png)\n");
      expect(() => (loadGuide as (dir: string) => Guide)(dir)).toThrow("images/none.png doesn't exist");
      // A link to a file outside the guide is not a picture of the guide.
      writeFileSync(join(dir, "outside.png"), "");
      symlinkSync(join(dir, "outside.png"), join(dir, "images", "linked.png"));
      writeFileSync(join(dir, "about.md"), "# What it does\n\n![The window](images/linked.png)\n");
      expect(() => (loadGuide as (dir: string) => Guide)(dir)).toThrow("images/linked.png doesn't exist");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it("keeps an old anchor working at the section that holds it now", () => {
    const guide = build(readme([["about", "What it does"]], [["intro", "about"]]), { "about.md": "# What it does\n" });
    expect(guide.ids).toContain("intro");
    expect(guide.sections).toContain('<section class="guide-section" id="about">\n<span id="intro"></span>');
  });

  it("shows a picture from images/, with its alt text", () => {
    const guide = build(
      readme([["about", "What it does"]]),
      { "about.md": "# What it does\n\n![The comparison window](images/about-window.png)\n" },
      { src: (path: string) => `../../docs/guide/${path}`, exists: () => true },
    );
    expect(guide.sections).toContain(
      '<img src="../../docs/guide/images/about-window.png" alt="The comparison window" loading="lazy" />',
    );
  });

  it.each([
    ["a link to a missing part", { "about.md": "# What it does\n\n[x](codex.md#nothing)\n" }, "codex.md has no part #nothing"],
    ["a link to a missing file", { "about.md": "# What it does\n\n[x](other.md)\n" }, "links to other.md"],
    ["a link outside the guide", { "about.md": "# What it does\n\n[x](../../README.md)\n" }, "links to ../../README.md"],
    ["an http link", { "about.md": "# What it does\n\n[x](http://example.com)\n" }, "links to http://example.com"],
    ["raw HTML", { "about.md": "# What it does\n\nA <b>bold</b> word.\n" }, "raw HTML (<b>)"],
    ["a block of raw HTML", { "about.md": "# What it does\n\n<div>x</div>\n" }, "raw HTML (<div>x</div>)"],
    ["a file README doesn't list", { "extra.md": "# Extra\n" }, "extra.md is not in README's table"],
    ["no # heading first", { "about.md": "Text first.\n\n# What it does\n" }, "about.md doesn't start with a # heading"],
    ["a second # heading", { "about.md": "# What it does\n\n# Again\n" }, 'second # heading: "Again"'],
    ["a title unlike README's", { "about.md": "# What it is\n" }, 'its title "What it is" is "What it does"'],
    ["a heading too deep", { "about.md": "# What it does\n\n###### Deep\n" }, '"Deep" is deeper than #####'],
    ["a picture without alt text", { "about.md": "# What it does\n\n![](images/a.png)\n" }, "has no alt text"],
    ["a picture outside images/", { "about.md": "# What it does\n\n![A](../a.png)\n" }, "isn't a .png in docs/guide/images/"],
    ["a picture that isn't a PNG", { "about.md": "# What it does\n\n![A](images/a.svg)\n" }, "isn't a .png in docs/guide/images/"],
    ["a heading too deep in a list", { "about.md": "# What it does\n\n- ###### Deep\n" }, '"Deep" is deeper than #####'],
    ["HTML in a picture's alt text", { "about.md": "# What it does\n\n![The <b>window</b>](images/a.png)\n" }, "raw HTML (<b>) in a picture's alt text"],
    ["an https link that isn't an address", { "about.md": "# What it does\n\n[x](https://)\n" }, "isn't a valid address"],
    ["a link in a title", { "codex.md": "# Use with [Codex](https://openai.com)\n" }, "its title has a link"],
  ])("stops on %s", (_name, changed, message) => {
    const base = { "about.md": "# What it does\n", "codex.md": "# Use with Codex\n" };
    expect(() => build(twoSections, { ...base, ...changed })).toThrow(message);
  });

  it("stops when a section listed in README has no file", () => {
    expect(() => build(twoSections, { "about.md": "# What it does\n" })).toThrow("codex.md is missing");
  });

  it("stops when two parts would have the same address", () => {
    const sections = readme([
      ["ask", "Ask"],
      ["ask-why", "Ask why"],
    ]);
    expect(() => build(sections, { "ask.md": "# Ask\n\n## Why\n", "ask-why.md": "# Ask why\n" })).toThrow(
      "#ask-why is both a part of ask.md",
    );
  });

  it("shows a 2× picture at half its pixels", () => {
    const guide = build(
      readme([["about", "What it does"]]),
      { "about.md": "# What it does\n\n![The window](images/about-window.png)\n" },
      { size: () => ({ width: 2560, height: 1426 }) },
    );
    expect(guide.sections).toContain('alt="The window" width="1280" height="713" loading="lazy" />');
  });

  it("stops when a picture doesn't exist", () => {
    expect(() =>
      build(
        readme([["about", "What it does"]]),
        { "about.md": "# What it does\n\n![A](images/none.png)\n" },
        { src: (path: string) => path, exists: () => false },
      ),
    ).toThrow("images/none.png doesn't exist");
  });
});

describe("a section's steps", () => {
  const one = readme([["about", "What it does"]]);
  const steps = (list: string) => build(one, { "about.md": `# What it does\n\nIntro.\n\n## Steps\n\n${list}\n\n## More\n\nText.\n` });

  it("come first, apart from the full text, with the reason of a step", () => {
    const guide = steps(
      "1. **Look at `A`.** It has [more](#more).\n2. **Opened by an agent?** Then B.\n\n   > **Why not `main`?** It is often behind.",
    );
    expect(guide.steps).toEqual({ about: ["Look at A", "Opened by an agent?"] });
    expect(guide.ids).toEqual(["about", "about-steps", "about-more"]);
    const [side, full] = guide.sections.split('<div class="guide-full">');
    expect(side).toContain("<p>Intro.</p>");
    expect(side).toContain('data-step="Look at A">\n<p class="guide-step-title">Look at <code>A</code></p>\n<p>It has <a href="#about-more">more</a>.</p>');
    expect(side).toContain('<blockquote class="guide-why"><p><strong>Why not <code>main</code>?</strong></p><p>It is often behind.</p></blockquote>');
    expect(full).toContain('<h3 id="about-more">More</h3>');
  });

  it("are a numbered list right under a first ## Steps", () => {
    const misplaced = "## Steps is the file's first part, with a numbered list right under it";
    expect(() => steps("- **Press it.** Now.")).toThrow(misplaced);
    expect(() => build(one, { "about.md": "# What it does\n\n## More\n\n## Steps\n\n1. **Press it.** Now.\n" })).toThrow(misplaced);
    expect(build(one, { "about.md": "# What it does\n\n## More\n\nText.\n" }).steps).toEqual({ about: [] });
  });

  it.each([
    ["no title", "1. Press it.", "step 1 isn't written as **Title.** Text"],
    ["no text", "1. **Press it.**", "step 1 isn't written as **Title.** Text"],
    ["a list inside", "1. **Press it.** Then:\n   - this", "step 1 can only have one quote"],
    ["a quote without a question", "1. **Press it.** Now.\n\n   > Because.", "step 1 can only have one quote"],
    ["a reason that isn't a question", "1. **Press it.** Now.\n\n   > **Because.** It works.", "step 1 can only have one quote"],
    ["a picture", "1. **Press it.** Now ![the button](images/x.png).", "step 1 has a picture"],
    ["two equal titles", "1. **Press it.** Once.\n2. **Press it.** Twice.", 'two steps "Press it"'],
    ["raw HTML", "1. **Press it.** <b>Now</b>.", "raw HTML (<b>)"],
  ])("stop the build with %s", (_name, list, message) => {
    expect(() => steps(list)).toThrow(message);
  });

  it("and their scenes must match, both ways", () => {
    const scenes = { about: { Look: { show: {} }, Gone: { show: {} } } };
    expect(sceneProblems({ about: ["Look", "Press"] }, scenes)).toEqual([
      'about.md: the step "Press" has no scene in site/guide/scenes.ts',
      'site/guide/scenes.ts: about.md has no step "Gone"',
    ]);
  });
});

describe("the guide in docs/guide/", () => {
  const dir = fileURLToPath(new URL("../../docs/guide/", import.meta.url));
  const guide = (loadGuide as (dir: string) => Guide)(dir);

  it("builds, with every section of README's table", () => {
    const { sections } = readOutline(readFileSync(`${dir}README.md`, "utf8"));
    expect(sections).toHaveLength(23);
    for (const { anchor } of sections) expect(guide.ids).toContain(anchor);
  });

  it("starts every section with its steps", () => {
    expect(Object.entries(guide.steps).filter(([, titles]) => titles.length === 0)).toEqual([]);
  });

  it("has every section the app links to", () => {
    for (const section of GUIDE_SECTIONS) expect(guide.ids).toContain(section);
  });

  it("has a scene for every step", () => {
    expect(sceneProblems(guide.steps)).toEqual([]);
  });

  it("links within the page only to its own addresses", () => {
    const ids = new Set(guide.ids);
    for (const [, id] of guide.sections.matchAll(/href="#([^"]*)"/g)) expect(ids).toContain(id);
  });
});
