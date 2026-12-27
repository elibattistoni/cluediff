/**
 * The product page (index.html): its facts are the guide's, its icons the
 * kit's, and its links and its script's hooks lead somewhere. How it behaves
 * is checked in a browser (docs/site.md).
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { icon, type IconName } from "./kit/icons";
import { BASE, FILES, HISTORY, STORY } from "./kit/project";

const read = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");
const html = read("./index.html").replace(/<!--[\s\S]*?-->/g, "");

/** A table's rows, as the text of their cells: "Yes" for a tick; without the small print. */
function rows(id: string): string[][] {
  const table = new RegExp(`<table id="${id}">([\\s\\S]*?)</table>`).exec(html)?.[1] ?? "";
  const body = /<tbody>([\s\S]*?)<\/tbody>/.exec(table)?.[1] ?? "";
  return [...body.matchAll(/<tr>([\s\S]*?)<\/tr>/g)].map(([, row]) =>
    [...row.matchAll(/<t[hd][^>]*>([\s\S]*?)<\/t[hd]>/g)].map(([, cell]) =>
      cell
        .replace(/<small>[\s\S]*?<\/small>/g, "")
        .replace(/<svg[^>]*aria-label="([^"]+)"[\s\S]*?<\/svg>/g, "$1")
        .replace(/<[^>]+>/g, "")
        .trim(),
    ),
  );
}

describe("the product page", () => {
  it("says what works with which agent as the guide does, row by row", () => {
    const guide = read("../docs/guide/works-with.md")
      .split("\n")
      .filter((line) => line.startsWith("|"))
      .slice(2)
      .map((line) => {
        const [name, claude, codex] = line.split("|").slice(1).map((cell) => cell.trim());
        const text = name
          .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
          .replace(/\*\*|`/g, "")
          .replace(/ \([^)]*\)$/, "");
        return [text, ...[claude, codex].map((cell) => cell.startsWith("Yes"))];
      });
    expect(guide.length).toBeGreaterThan(5);
    expect(rows("by-agent").map(([name, claude, codex]) => [name, claude === "Yes", codex === "Yes"])).toEqual(guide);
  });

  it("makes clear that Open with works without Codex CLI", () => {
    const note = /Open with → ClueDiff<small>([^<]+)<\/small>/.exec(html)?.[1];
    expect(note).toContain("No Codex CLI needed");
  });

  it("offers one release's disk image, with its version and size under each button", () => {
    const blocks = [...html.matchAll(/<div class="download">\s*<a class="button" href="([^"]+)">Get it for macOS<\/a>\s*<p class="fine">(ClueDiff [^<]+<br \/>macOS, Apple Silicon)<\/p>\s*<\/div>/g)];
    expect(blocks).toHaveLength(2);
    const [[, link, line]] = blocks;
    const version = /^ClueDiff (\d+\.\d+\.\d+) · \d+\.\d MB<br \/>/.exec(line)?.[1];
    const file = `/releases/download/v${version}/ClueDiff_${version}_aarch64.dmg`;
    expect(link).toBe(`https://github.com/elibattistoni/cluediff${file}`);
    expect(blocks[1].slice(1)).toEqual([link, line]);
  });

  it("names a link-preview image that is published, with its real size", () => {
    const tag = (name: string) => new RegExp(`<meta\\s+(?:property|name)="${name}"\\s+content="([^"]*)"`).exec(html)?.[1];
    expect(tag("og:image")).toBe("https://cluediff.com/og.png");
    // Vite copies site/public/ to the site's root, names unchanged.
    const png = readFileSync(new URL("./public/og.png", import.meta.url));
    expect(png.toString("latin1", 1, 4)).toBe("PNG");
    expect([png.readUInt32BE(16), png.readUInt32BE(20)]).toEqual([1200, 630]);
    expect([tag("og:image:width"), tag("og:image:height")]).toEqual(["1200", "630"]);
    expect(tag("og:image:type")).toBe("image/png");
    expect(tag("og:image:alt")?.length).toBeGreaterThan(40);
    expect(tag("twitter:card")).toBe("summary_large_image");
  });

  // The demo's page is the app's own index.html, with what vite.demo.config.ts adds to it.
  it.each(["./index.html", "./guide/index.html", "./privacy/index.html", "../index.html", "../vite.demo.config.ts"])(
    "lets search engines list %s",
    (path) => {
      expect(read(path)).not.toMatch(/noindex/i);
    },
  );

  it("never says that Linux has something already", () => {
    const linux = rows("by-system").map((row) => row[2]);
    expect(linux.length).toBeGreaterThan(3);
    for (const cell of linux) expect(["planned", "no", "not decided"]).toContain(cell);
  });

  it("has no hint at a paid version", () => {
    expect(html).not.toMatch(/\bPro\b|\bprice|one-time|subscription/i);
  });

  it.each([...html.matchAll(/<symbol id="icon-([a-z]+)"[^>]*>([\s\S]*?)<\/symbol>/g)].map(([, name, shape]) => [name, shape]))(
    "the icon %s is the kit's",
    (name, shape) => {
      expect(icon(name as IconName)).toContain(`>${shape}</svg>`);
    },
  );

  it("has every icon and section its links name, each id once", () => {
    const ids = [...html.matchAll(/\sid="([^"]+)"/g)].map(([, id]) => id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const [, id] of html.matchAll(/href="#([^"]+)"/g)) expect(ids).toContain(id);
    for (const [, id] of read("./page.ts").matchAll(/byId\("([^"]+)"\)/g)) expect(ids).toContain(id);
  });

  it("shows the guide's real pictures under the tab they belong to, with their alt text and size", () => {
    const expected: Record<string, string[]> = {
      terminal: ["claude-code-button-terminal.png"],
      desktop: ["claude-code-button-app.png"],
      chatgpt: ["codex-open-with.png", "codex-environment-action.png"],
      shell: [],
    };
    const guide = read("../docs/guide/claude-code.md") + read("../docs/guide/codex.md");
    for (const [way, files] of Object.entries(expected)) {
      const block = new RegExp(`<div data-way="${way}"[^>]*>([\\s\\S]*?)\\n            </div>`).exec(html)?.[1] ?? "";
      expect(block, way).toContain("<p>");
      const pictures = [...block.matchAll(/<img src="\.\.\/docs\/guide\/images\/([\w-]+\.png)"([^>]*)>/g)];
      expect(pictures.map(([, file]) => file), way).toEqual(files);
      for (const [, file, attributes] of pictures) {
        const png = readFileSync(new URL(`../docs/guide/images/${file}`, import.meta.url));
        const alt = /\salt="([^"]+)"/.exec(attributes)?.[1] ?? "";
        expect(alt.length).toBeGreaterThan(40);
        expect(guide).toContain(`![${alt}](images/${file})`);
        expect(attributes).toContain(`width="${png.readUInt32BE(16)}" height="${png.readUInt32BE(20)}"`);
      }
    }
  });

  it("tells the made-up project's numbers as they are", () => {
    const committed = new Set(HISTORY.filter((c) => c.own).flatMap((c) => c.files.map((f) => f.path)));
    expect(html).toContain(`${FILES.length} files changed`);
    expect(html).toContain(`${FILES.length} files, ${FILES.length - committed.size} not committed`);
    expect(html).toContain(`<small>${BASE.id}</small>`);
    expect(html).toContain(`why line ${STORY.lines.from} is there`);
  });
});
