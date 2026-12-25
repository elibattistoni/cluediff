/**
 * The PR tab's list and description (T320), rendered to HTML without a
 * browser. Titles, names and descriptions are other people's text: nothing
 * in them may become HTML, a link or a picture.
 */
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { ChangedFile, Commit, FileId, PullCommits, PullId, PullRequest, PullRequests, PullsWhich } from "./backend";
import { MarkdownText } from "./MarkdownText";
import { OpenedPull } from "./OpenedPull";
import {
  commitPlace,
  descriptionText,
  mergeNote,
  newerPull,
  nextCommit,
  promptSide,
  pullSides,
  sameFile,
  shownPull,
  sideText,
} from "./pulls";
import { PullOverview, PullsPanel } from "./PullsPanel";
import type { AsyncState } from "./useAsync";
import { NOT_ASKED, askAgain, askFor } from "./usePullLists";
import type { OpenedReview } from "./usePullReview";

const pull: PullRequest = {
  number: 7,
  title: "Fix login",
  author: "octo",
  state: "open",
  draft: false,
  base: "main",
  head: "fix/login",
  ends: { base: "1".repeat(40), head: "0".repeat(40) },
  version: 0,
  fromFork: false,
  updated: "2026-12-14T20:56:37Z",
  body: "Why.",
};

const nothing = () => {};
const list = (state: AsyncState<PullRequests>, which: PullsWhich = "open", selected: number | null = null) =>
  renderToStaticMarkup(
    <PullsPanel
      state={state}
      which={which}
      onChooseWhich={nothing}
      selected={selected}
      onSelect={nothing}
      onOpen={nothing}
    />,
  );
const panel = (data: PullRequests, selected: number | null = null, which?: PullsWhich) =>
  list({ status: "ok", data, reloading: false }, which, selected);
const overview = (
  changes: Partial<PullRequest>,
  commits: AsyncState<PullCommits> | null = null,
  commit: string | null = null,
) => renderToStaticMarkup(<PullOverview pull={{ ...pull, ...changes }} commits={commits} commit={commit} onCommit={nothing} />);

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
    const none = { kind: "listed", github: "octo/app", pulls: [], more: false } as const;
    expect(panel({ ...none, pulls: [] })).toContain("No open pull requests.");
    expect(panel({ ...none, pulls: [] })).toContain("under Closed");
    expect(panel({ ...none, pulls: [] }, null, "closed")).toContain("No closed pull requests.");
    const more = panel({ ...none, pulls: [pull], more: true });
    expect(more).toContain("Only the newest 1");
    // The number alone would read as all of them.
    expect(more).toContain('aria-label="The newest 1 open pull requests"');
    // The closed ones come by their last update.
    const closed = panel({ ...none, pulls: [pull], more: true }, null, "closed");
    expect(closed).toContain("Only the 1 updated last");
    expect(closed).toContain('aria-label="The 1 closed pull requests updated last"');
  });

  it("says which are drafts, merged or closed", () => {
    const tags = (changes: Partial<PullRequest>) =>
      panel({ kind: "listed", github: "octo/app", pulls: [{ ...pull, ...changes }], more: false }).match(
        /(?<=class="tag">)\w+/g,
      );
    expect(tags({})).toBeNull();
    expect(tags({ draft: true })).toEqual(["draft"]);
    expect(tags({ state: "merged" })).toEqual(["merged"]);
    // A draft can be closed: that says more.
    expect(tags({ state: "closed", draft: true })).toEqual(["closed"]);
  });

  it("keeps the switch while a list loads or fails", () => {
    const on = /aria-checked="true"[^>]*>(\w+)/;
    expect(list({ status: "loading" }, "closed").match(on)?.[1]).toBe("Closed");
    expect(list({ status: "error", error: "x" }).match(on)?.[1]).toBe("Open");
    // Neither list can be had.
    expect(panel({ kind: "signedOut" })).not.toContain("radiogroup");
  });

  it("is asked for when it is shown, and again on a refresh", () => {
    const opened = askAgain(NOT_ASKED);
    expect(opened).toEqual({ which: "open", open: 1, closed: 0 });
    const closed = askFor(opened, "closed");
    expect(closed).toEqual({ which: "closed", open: 1, closed: 1 });
    expect(askAgain(closed)).toEqual({ which: "closed", open: 1, closed: 2 });
    expect(askFor(closed, "closed")).toBe(closed);
    expect(askFor(closed, "open")).toEqual({ which: "open", open: 2, closed: 1 });
  });

  it("says what to do when there is no list", () => {
    expect(panel({ kind: "notOnGithub" })).toContain("no remote on github.com");
    const missing = panel({ kind: "noCli", error: "GitHub CLI not found." });
    expect(missing).toContain("GitHub CLI not found.");
    expect(missing).toContain("brew install gh");
    expect(panel({ kind: "signedOut" })).toContain("gh auth login");
    const failed = list({ status: "error", error: "Couldn't reach GitHub." });
    expect(failed).toContain("Couldn&#x27;t reach GitHub.");
  });
});

/** Commit `n` of a pull request that split off at commit 0: its id is `n`, 40 times. */
const commit = (n: number, changes: Partial<Commit> = {}): Commit => ({
  id: String(n).repeat(40),
  shortId: String(n).repeat(7),
  author: "octo",
  date: "2026-12-14T20:56:37Z",
  summary: `Step ${n}`,
  parents: [String(n - 1).repeat(40)],
  shallow: false,
  ...changes,
});
const opened = (commits: Commit[], total = commits.length): PullCommits => ({
  pull: "pull-1" as PullId,
  head: commits[commits.length - 1].id,
  splitOff: commit(0).id,
  commits,
  total,
});
const three = opened([commit(1), commit(2), commit(3)]);

describe("the overview's facts and commits", () => {
  const ok = (data: PullCommits) => ({ status: "ok", data, reloading: false }) as const;
  const text = (html: string) => html.replace(/<[^>]+>/g, "");

  it("says what became of it", () => {
    expect(text(overview({}))).toContain("octo wants to merge fix/login into main");
    expect(text(overview({ state: "merged" }))).toContain("octo&#x27;s fix/login was merged into main");
    expect(text(overview({ state: "closed", fromFork: true }))).toContain(
      "octo wanted to merge fix/login (from a fork) into main",
    );
  });

  it("names the branches as the bar does, special spaces shown", () => {
    expect(text(overview({ head: "fix\u00A0login", base: "main\u2003x" }))).toContain(
      "octo wants to merge fix⟨U+00A0⟩login into main⟨U+2003⟩x",
    );
  });

  it("lists the commits once they are there, with the one picked", () => {
    const html = overview({}, ok(three), commit(2).id);
    expect(html.match(/class="pull-aside-commit[ "]/g)).toHaveLength(3);
    expect(html.match(/aria-current="true"[^>]*title="([^"\n]+)/)?.[1]).toBe("Step 2");
    expect(html).not.toContain("Only the newest");
    expect(overview({}, ok(opened([commit(7), commit(8)], 300)))).toContain("Only the newest 2");
  });

  it("says when they will be there", () => {
    expect(overview({})).toContain("once you open the pull request");
    expect(overview({}, { status: "loading" })).toContain("once downloaded");
  });

  it("shows a commit's message as text", () => {
    const html = overview({}, ok(opened([commit(1, { summary: "<img src=x>\u202e", author: "<b>me</b>" })])));
    expect(html).not.toMatch(/<(img|b)[ >]/);
    expect(html).not.toContain("\u202e");
  });
});

describe("what an opened pull request compares", () => {
  const sides = (commits: PullCommits | null, one: string | null) => {
    const { a, b } = pullSides(pull, commits, one);
    return [`${a.icon} ${sideText(a)}`, `${b.icon} ${sideText(b)}`];
  };

  it("is its branches, at where it split off and its newest commit", () => {
    expect(sides(three, null)).toEqual(["branch main 0000000", "branch fix/login 3333333"]);
    // Not opened yet: where it split off isn't known.
    expect(sides(null, null)).toEqual(["branch main", "branch fix/login 0000000"]);
  });

  it("is a commit and the one before it", () => {
    expect(sides(three, commit(2).id)).toEqual(["commit Step 1 1111111", "commit Step 2 2222222"]);
    expect(sides(three, commit(1).id)).toEqual(["branch main 0000000", "commit Step 1 1111111"]);
    const first = opened([commit(1, { parents: [] })]);
    expect(sides(first, commit(1).id)[0]).toBe("commit Nothing (first commit)");
    // Its parent isn't among those listed.
    const cut = opened([commit(7), commit(8)], 8);
    expect(sides(cut, commit(7).id)[0]).toBe("commit Commit 6666666");
  });
});

describe("a side in \"Copy for agent\"", () => {
  const named = (commits: PullCommits, one: string | null) => {
    const { a, b } = pullSides(pull, commits, one);
    return [promptSide(a), promptSide(b)];
  };
  const rev = (label: string, id: string) => ({ label, side: { kind: "rev", rev: id } });

  it("has its full id, and never a commit's message", () => {
    expect(named(three, null)).toEqual([rev("main", three.splitOff), rev("fix/login", three.head)]);
    expect(named(three, commit(2).id)).toEqual([rev("commit", commit(1).id), rev("commit", commit(2).id)]);
    expect(named(three, commit(1).id)[0]).toEqual(rev("main", three.splitOff));
    const first = opened([commit(1, { parents: [] })]);
    expect(named(first, commit(1).id)[0].side).toEqual({ kind: "empty" });
  });
});

describe("new commits of the opened pull request", () => {
  const listed = (changes: Partial<PullRequest>, github = "octo/app"): PullRequests => ({
    kind: "listed",
    github,
    pulls: [{ ...pull, ...changes }],
    more: false,
  });
  const now = { github: "octo/app", pull };
  const pushed = { ends: { ...pull.ends, head: "9".repeat(40) } };

  it("are there when the list has another newest commit", () => {
    expect(newerPull(listed(pushed), now)?.ends).toEqual(pushed.ends);
  });

  it("aren't when only its text or its base branch changed, or the list doesn't have it", () => {
    expect(newerPull(listed({ body: "Edited." }), now)).toBeNull();
    expect(newerPull(listed({ ends: { ...pull.ends, base: "9".repeat(40) } }), now)).toBeNull();
    expect(newerPull(listed({ ...pushed, number: 8 }), now)).toBeNull();
    expect(newerPull(listed(pushed, "other/app"), now)).toBeNull();
    expect(newerPull(null, now)).toBeNull();
    expect(newerPull(listed(pushed), null)).toBeNull();
  });
});

describe("the same file in another list", () => {
  const file = (path: string, oldPath: string | null = null): ChangedFile => ({
    kind: oldPath === null ? "modified" : "renamed",
    id: (oldPath === null ? path : `${oldPath}\0${path}`) as FileId,
    path,
    oldPath,
  });

  it("is found by its path when it is renamed in only one of them", () => {
    const [changed, renamed] = [file("z.ts"), file("z.ts", "old.ts")];
    expect(sameFile([file("a.ts"), renamed], changed)).toBe(renamed);
    expect(sameFile([file("a.ts"), changed], renamed)).toBe(changed);
  });

  it("is the one with its id first: two names that aren't UTF-8 can look the same", () => {
    const [first, second] = ["1", "2"].map((id) => ({ ...file("a\\xFF"), id: id as FileId }));
    expect(sameFile([first, second], second)).toBe(second);
  });

  it("is none when the list doesn't have it", () => {
    expect(sameFile([file("a.ts")], file("z.ts"))).toBeUndefined();
    expect(sameFile([file("a.ts")], null)).toBeUndefined();
  });
});

describe("going through the commits", () => {
  it("goes from the whole pull request to its last commit, and back", () => {
    const ids: unknown[] = [];
    for (let at: string | null | undefined = null; at !== undefined; at = nextCommit(three.commits, at, 1)) ids.push(at);
    expect(ids).toEqual([null, commit(1).id, commit(2).id, commit(3).id]);
    expect(nextCommit(three.commits, commit(1).id, -1)).toBeNull();
    expect(nextCommit(three.commits, null, -1)).toBeUndefined();
  });

  it("counts the commits that aren't listed", () => {
    expect(commitPlace(three, commit(2).id)).toBe(2);
    expect(commitPlace(opened([commit(7), commit(8)], 300), commit(8).id)).toBe(300);
  });

  it("says where a merge's changes come from", () => {
    const merge = (from: string) => commit(3, { parents: [commit(2).id, from] });
    const note = (from: string, total = 3) =>
      mergeNote(pull, opened([commit(1), commit(2), merge(from)], total), merge(from));
    expect(note("f".repeat(40))).toBe("Brings main into the branch: these changes come from main.");
    // Another branch of the same pull request, or maybe one: not from main.
    expect(note(commit(1).id)).toContain("A merge");
    expect(note("f".repeat(40), 300)).toContain("A merge");
    expect(mergeNote(pull, three, commit(2))).toBeNull();
  });
});

describe("the opened pull request's panel", () => {
  const idle = { status: "idle" } as const;
  const ok = (data: PullCommits) => ({ status: "ok", data, reloading: false }) as const;
  const show = (changes: Partial<OpenedReview>) => {
    const review = {
      opened: { github: "octo/app", pull, time: 1 },
      open: nothing,
      openNewer: nothing,
      close: nothing,
      commits: ok(three),
      retry: nothing,
      reread: nothing,
      commit: null,
      chooseCommit: nothing,
      files: idle,
      rows: [],
      lineCounts: new Map(),
      counting: false,
      selected: undefined,
      showsOverview: true,
      showOverview: nothing,
      selectFile: nothing,
      toggleFolder: nothing,
      contents: idle,
      ...changes,
    };
    return renderToStaticMarkup(<OpenedPull review={review} onClose={nothing} onOpenInGitHub={async () => {}} />);
  };

  it("says that the commits are on their way, or why they aren't", () => {
    expect(show({ commits: { status: "loading" } })).toContain("Downloading the commits…");
    const failed = show({ commits: { status: "error", error: "Couldn't reach GitHub." } });
    expect(failed).toContain("Couldn&#x27;t reach GitHub.");
    expect(failed).toContain("Try again");
    expect(failed).not.toContain("Files");
  });

  it("has a menu of the commits, and says where one is", () => {
    const whole = show({});
    expect(whole.match(/role="option"/g)).toHaveLength(4);
    expect(whole).toContain("All 3 commits");
    expect(whole).not.toContain("2 of 3");
    expect(show({ commit: commit(2).id })).toContain("2 of 3");
  });

  it("has no menu for a single commit", () => {
    const html = show({ commits: ok(opened([commit(1)])) });
    expect(html).toContain("1 commit · ");
    expect(html).not.toContain('role="combobox"');
  });

  it("says when the menu doesn't have them all", () => {
    expect(show({ commits: ok(opened([commit(7), commit(8)], 300)) })).toContain("Only the newest 2");
  });

  it("shows a stranger's titles as text", () => {
    const evil = "<img src=x onerror=alert(1)>\u202e";
    const html = show({
      opened: { github: "octo/app", pull: { ...pull, title: evil }, time: 1 },
      commits: ok(opened([commit(1, { summary: evil }), commit(2)])),
    });
    expect(html).not.toContain("<img");
    expect(html).not.toContain("\u202e");
  });
});
