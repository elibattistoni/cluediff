/**
 * The PR tab's list and description (T320), rendered to HTML without a
 * browser. Titles, names and descriptions are other people's text: nothing
 * in them may become HTML, a link or a picture.
 */
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { PullRequest, PullRequests } from "./backend";
import { MarkdownText } from "./MarkdownText";
import { descriptionText, shownPull } from "./pulls";
import { PullOverview, PullsPanel } from "./PullsPanel";

const pull: PullRequest = {
  number: 7,
  title: "Fix login",
  author: "octo",
  draft: false,
  base: "main",
  head: "fix/login",
  headCommit: "0".repeat(40),
  fromFork: false,
  updated: "2026-12-14T20:56:37Z",
  body: "Why.",
};

const nothing = () => {};
const panel = (data: PullRequests, selected: number | null = null) =>
  renderToStaticMarkup(
    <PullsPanel state={{ status: "ok", data, reloading: false }} selected={selected} onSelect={nothing} />,
  );
const overview = (changes: Partial<PullRequest>) =>
  renderToStaticMarkup(<PullOverview pull={{ ...pull, ...changes }} onOpen={async () => {}} />);

/** A description as shown; the overview loads this part on its own, after the first drawing. */
const body = (text: string) => renderToStaticMarkup(<MarkdownText text={descriptionText(text)} />);

describe("a pull request's description", () => {
  it("leaves out a template's comments", () => {
    expect(body("<!-- Describe\nyour change -->\r\nFixes it.<!-- x -->\r\n")).toBe("<p>Fixes it.</p>");
    expect(body("<!-- a --><!-- b --> kept")).toBe("<p> kept</p>");
    expect(body("<details>\n<!-- a -->\nkept")).not.toContain("a --");
    expect(descriptionText("<!-- only a hint -->\n")).toBe("");
    // One that never closes stays, so nothing after it is lost unseen.
    expect(body("a <!-- b")).toContain("a &lt;!-- b");
    expect(body("<!-- a\n\nb")).toContain("b");
    // In code it is no comment.
    expect(body("```html\n<!-- a -->\n```")).toBe("<pre>&lt;!-- a --&gt;</pre>");
    expect(body("`<!-- a -->`")).toBe("<p><code>&lt;!-- a --&gt;</code></p>");
  });

  it("can start with indented code", () => {
    expect(body("\n    one\n      two\n\nthree")).toBe("<pre>one\n  two</pre><p>three</p>");
  });

  it("puts code of two lines on one, without the marks around it", () => {
    expect(body("> `one\n> two`")).toBe("<blockquote><p><code>one two</code></p></blockquote>");
    expect(body("- `one\n  two`")).toBe("<ul><li><p><code>one two</code></p></li></ul>");
  });

  it("tells where a link really goes", () => {
    expect(body("[https://good.test](https://evil.test)")).toBe(
      '<p><span class="markdown-link" title="https://evil.test">https://good.test</span></p>',
    );
    expect(body("[](https://evil.test)")).toBe(
      '<p><span class="markdown-link" title="https://evil.test">https://evil.test</span></p>',
    );
    expect(body("[https://good.test]")).toBe("<p>[https://good.test]</p>");
  });

  it("shows hidden characters, and keeps lines and tabs", () => {
    const shown = descriptionText("one\n\ttwo ‮ three");
    expect(shown).toContain("one\n\ttwo ");
    expect(shown).not.toContain("‮");
  });

  it("has no HTML, links or pictures of its own", () => {
    const unsafe = /<(img|a|b|i|script)[ >]| (href|src)="/;
    const written =
      '![p](https://evil.test/p.png) [l](https://evil.test) <https://evil.test/a> https://evil.test/b\n\n' +
      '<img src="https://evil.test/q.png"> <a href="javascript:x">y</a>\n\n' +
      "<script>alert(1)</script>\n\n[![b](https://evil.test/b.png)](javascript:x)";
    expect(
      overview({ title: "<img src=x onerror=alert(1)>", author: "<b>me</b>", head: "<i>x</i>", body: written }),
    ).not.toMatch(unsafe);
    const html = body(written);
    expect(html).not.toMatch(unsafe);
    // A link's address is told, not followed.
    expect(html).toContain('<span class="markdown-link" title="https://evil.test">l</span>');
    expect(html).toContain("[picture: p]");
    expect(html).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
  });

  it("is formatted like on GitHub", () => {
    expect(body("## The **switch**")).toBe('<h4 class="markdown-h2"> The <strong>switch</strong></h4>');
    expect(body("- a\n  - `b`\n- c")).toBe("<ul><li><p>a</p><ul><li><p><code>b</code></p></li></ul></li><li><p>c</p></li></ul>");
    expect(body("3. a\n4. b")).toBe('<ol start="3"><li><p>a</p></li><li><p>b</p></li></ol>');
    expect(body("- [x] done")).toContain('<input type="checkbox" disabled="" checked=""/> done');
    expect(body("> a\n> b")).toBe("<blockquote><p>a\n b</p></blockquote>");
    expect(body("1. a\n\n   ```sh\n   x\n     y\n   ```")).toContain("<pre>x\n  y</pre>");
    expect(body("*a* ~~b~~ \\* &lt; &nope; ``a`b``")).toBe("<p><em>a</em> <del>b</del> * &lt; &amp;nope; <code>a`b</code></p>");
    // Brackets that are no link stay.
    expect(body("[T320] x")).toBe("<p>[T320] x</p>");
  });

  it("keeps a table's empty cells in their column", () => {
    const html = body("| a | b | c |\n|---|---|---|\n| 1 | | 3 |\n| | 2 |");
    expect(html).toContain("<tr><td>1</td><td></td><td>3</td></tr><tr><td></td><td>2</td></tr>");
  });

  it("has only the table cells that were written, and all of them", () => {
    expect(body("| a |\n|---|\n| 1 | 2 |")).toContain("<tr><td>1</td><td>2</td></tr>");
    // Filled up to the header, these rows would be 8 million cells.
    const wide = "|a".repeat(4_000) + "|\n" + "|-".repeat(4_000) + "|\n" + "|b|\n".repeat(2_000);
    expect(body(wide).split("<td>")).toHaveLength(2_001);
  });

  it("shows a hidden character written as an entity", () => {
    expect(body("a&#x202e;b")).toContain("a⟨U+202E⟩b");
  });

  it("survives a text made to break it", () => {
    for (const text of [">", "- ", "*a ", "[", "**"]) {
      expect(body(text.repeat(20_000 / text.length) + "end")).toContain("end");
    }
    expect(body(">".repeat(20_000) + "end").split("<blockquote>").length).toBeLessThan(50);
    // Pictures in pictures: too deep for the parser too, so as typed.
    expect(body("![".repeat(10_000) + "end" + "](b)".repeat(10_000))).toContain("end");
    // Longer than GitHub allows: as typed.
    expect(body("# a\n".repeat(20_000))).toContain("# a");
  });

  it("says when there is none", () => {
    expect(overview({ body: " \n" })).toContain("No description.");
  });
});

describe("the pull request picked", () => {
  it("is shown only from the repository it was picked in", () => {
    const listed = (github: string): PullRequests => ({ kind: "listed", github, pulls: [pull], more: false });
    const picked = { github: "octo/app", number: 7 };
    expect(shownPull(listed("octo/app"), picked)).toBe(pull);
    // The remote changed: its number 7 is another pull request.
    expect(shownPull(listed("new/app"), picked)).toBeUndefined();
    expect(shownPull(listed("octo/app"), { ...picked, number: 8 })).toBeUndefined();
    expect(shownPull({ kind: "signedOut" }, picked)).toBeUndefined();
    expect(shownPull(null, picked)).toBeUndefined();
  });
});

describe("the list of pull requests", () => {
  it("names the repository and each pull request", () => {
    const html = panel(
      { kind: "listed", github: "octo/app", pulls: [pull, { ...pull, number: 6, author: null, draft: true }], more: false },
      7,
    );
    expect(html).toContain("octo/app");
    expect(html.match(/role="option"/g)).toHaveLength(2);
    expect(html.match(/aria-selected="true"/g)).toHaveLength(1);
    expect(html).toContain("ghost");
    expect(html).toContain("draft");
  });

  it("says when there are none, and when there are more", () => {
    expect(panel({ kind: "listed", github: "octo/app", pulls: [], more: false })).toContain(
      "No open pull requests in octo/app",
    );
    expect(panel({ kind: "listed", github: "octo/app", pulls: [pull], more: true })).toContain("Only the newest 1");
  });

  it("says what to do when there is no list", () => {
    expect(panel({ kind: "notOnGithub" })).toContain("no remote on github.com");
    const missing = panel({ kind: "noCli", error: "GitHub CLI not found." });
    expect(missing).toContain("GitHub CLI not found.");
    expect(missing).toContain("brew install gh");
    expect(panel({ kind: "signedOut" })).toContain("gh auth login");
    const failed = renderToStaticMarkup(
      <PullsPanel state={{ status: "error", error: "Couldn't reach GitHub." }} selected={null} onSelect={nothing} />,
    );
    expect(failed).toContain("Couldn&#x27;t reach GitHub.");
  });
});
