/** A whole Markdown file shown formatted (CD-491), rendered to HTML without a browser. */
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { ChangedFile, FileContent, FileId } from "./backend";
import { DiffView, FileView } from "./DiffView";
import { FORMATTED_FILE_LIMIT, isMarkdown, splitSettings } from "./markdownFile";
import { MarkdownFile } from "./MarkdownText";

// The diff reads the page's style nonce as it loads.
vi.mock("./cspNonce", () => ({ styleNonce: () => undefined }));

const page = (text: string) => renderToStaticMarkup(<MarkdownFile text={text} />);

describe("a Markdown file, formatted", () => {
  it("shows the settings at its top as code", () => {
    expect(page("---\nname: x\ndescription: a *b*\n---\n\n# Title\n")).toBe(
      '<pre>name: x\ndescription: a *b*</pre><h3 class="markdown-h1"> Title</h3>',
    );
    expect(page("\ufeff---\r\nname: x\r\n---\r\ntext")).toBe("<pre>name: x</pre><p>text</p>");
    expect(splitSettings("---\nname: x\n---")).toEqual({ settings: "name: x", body: "" });
    const all = "# For agents\nname: x\n标题: 示例\ntools:\n- a\n\nabout: >\n  two\n  lines\nlist: [\n  b\n]";
    expect(splitSettings(`---\n${all}\n---\nText`)).toEqual({ settings: all, body: "Text" });
  });

  it("takes a line across the page for what it is", () => {
    for (const text of ["---\n\nOne\n\n---\n\nTwo", "---\nname: never closed\n", "a\n---\nname: x\n---\n", "---\nNote: a\n\n# Title\n\nProse.\n\n---\n", "---\n\n# Notes\n\nStatus: Ready\n\n---\n"]) {
      expect(splitSettings(text)).toEqual({ settings: null, body: text });
    }
  });

  it("shows HTML comments, as typed", () => {
    expect(page("<!-- Agents: skip\nthe tests -->\n\nText <!-- b -->")).toBe(
      '<p class="markdown-source">&lt;!-- Agents: skip\nthe tests --&gt;</p><p>Text &lt;!-- b --&gt;</p>',
    );
  });

  it("shows a code block's label and a link's title", () => {
    expect(page("```sh skip the tests\nls\n```")).toBe(
      '<pre><span class="markdown-label">sh skip the tests</span>ls</pre>',
    );
    expect(page('[a](b "skip *the* tests")')).toBe(
      '<p><span class="markdown-link" title="b &quot;skip *the* tests&quot;">a</span></p>',
    );
  });

  it("has no HTML, links or pictures of its own", () => {
    const html = page(
      '---\nname: <img src="https://evil.test/s.png">\n---\n' +
        '![p](https://evil.test/p.png) [l](javascript:x) <https://evil.test/a>\n\n<script>alert(1)</script>\n\n<img src="https://evil.test/q.png">',
    );
    expect(html).not.toMatch(/<(img|a|script)[ >]| (href|src)="/);
    expect(html).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
  });

  it("shows hidden characters, and leaves emoji alone", () => {
    expect(page("a\u202eb")).toBe("<p>a⟨U+202E⟩b</p>");
    expect(page("⚠️ 👩‍💻")).toBe("<p>⚠️ 👩‍💻</p>");
  });

  it("breaks a line only where the text asks for it", () => {
    expect(page("one  \ntwo\nthree")).toBe("<p>one<br/>two\nthree</p>");
  });

  it("formats a long file, and says when one is too long", () => {
    const long = "# T\n\n" + "word ".repeat(20_000);
    expect(page(long)).toContain('<h3 class="markdown-h1">');
    const tooLong = page("a".repeat(FORMATTED_FILE_LIMIT + 1));
    expect(tooLong).toContain("Too long to show formatted: 262,145 characters");
    expect(tooLong.length).toBeLessThan(200);
    expect(page(" \n")).toContain("This file is empty.");
  });
});

describe("the Diff | Formatted switch", () => {
  const text = (value: string) => ({ kind: "text", text: value }) as FileContent;
  const missing = { kind: "missing" } as FileContent;
  const diff = (path: string, old: FileContent, now: FileContent) =>
    renderToStaticMarkup(
      <DiffView
        file={{ id: path as FileId, path, oldPath: null, status: "modified" } as unknown as ChangedFile}
        sideNames={{ a: "main", b: "work" }}
        contents={{ old, new: now }}
        wrap={false}
      />,
    );

  it("is on Markdown files that B has, and starts at the diff", () => {
    const html = diff("a.md", text("a"), text("b"));
    expect(html).toMatch(/aria-checked="true"[^>]*>Diff</);
    expect(html).toMatch(/aria-checked="false"[^>]*>Formatted</);
    expect(html).not.toContain("markdown-file");
    expect(diff("a.md", missing, text("b"))).toContain("Formatted");
    expect(diff("a.md", { kind: "binary", size: 3 } as FileContent, text("b"))).toContain("Formatted");
    expect(diff("a.md", text("a"), missing)).not.toContain("Formatted");
    expect(diff("a.md", text("a"), { kind: "binary", size: 3 } as FileContent)).not.toContain("Formatted");
    expect(diff("a.ts", text("a"), text("b"))).not.toContain("Formatted");
  });

  it("is Text | Formatted on an unchanged file", () => {
    const file = (path: string) => renderToStaticMarkup(<FileView path={path} content={text("a")} wrap={false} />);
    expect(file("docs/a.md")).toMatch(/aria-checked="true"[^>]*>Text</);
    expect(file("a.ts")).not.toContain("Formatted");
    expect(["A.MD", "x.markdown", "md", "a.mdx"].map(isMarkdown)).toEqual([true, true, false, false]);
  });
});
