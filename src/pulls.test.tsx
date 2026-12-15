/**
 * The PR tab's list and description (T320), rendered to HTML without a
 * browser. Titles, names and descriptions are other people's text: nothing
 * in them may become HTML, a link or a picture.
 */
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { PullRequest, PullRequests } from "./backend";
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

describe("a pull request's description", () => {
  it("leaves out a template's comments", () => {
    expect(descriptionText("<!-- Describe\nyour change -->\r\nFixes it.<!-- x -->\r\n")).toBe("Fixes it.");
    expect(descriptionText("<!-- only a hint -->")).toBe("");
    // One that never closes stays, so nothing after it is lost unseen.
    expect(descriptionText("a <!-- b")).toBe("a <!-- b");
  });

  it("shows hidden characters, and keeps lines and tabs", () => {
    const shown = descriptionText("one\n\ttwo ‮ three");
    expect(shown).toContain("one\n\ttwo ");
    expect(shown).not.toContain("‮");
  });

  it("is text only: no HTML, links or pictures", () => {
    const html = overview({
      title: "<img src=x onerror=alert(1)>",
      author: "<b>me</b>",
      head: "<i>x</i>",
      body: '![p](https://evil.test/p.png) [l](https://evil.test) <img src="https://evil.test/q.png"> <a href="javascript:x">y</a>',
    });
    expect(html).not.toMatch(/<img|<a[ >]|<b>|<i>/);
    expect(html).toContain("![p](https://evil.test/p.png)");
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
