/**
 * What the start screen's git line shows: the git in use or why none can
 * be used, and its buttons. Rendered to HTML, without a browser.
 */
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { GitInfo } from "./backend";
import { GitLineView, gitLineStays } from "./GitLine";

const nothing = () => {};
const found: GitInfo = {
  chosen: false,
  canChoose: true,
  git: { path: "/opt/homebrew/bin/git", version: "git version 2.54.0" },
  error: null,
};

function line(info: GitInfo | null, problem: string | null = null, busy = false): string {
  return renderToStaticMarkup(
    <GitLineView info={info} problem={problem} busy={busy} onChange={nothing} onAutomatic={nothing} />,
  );
}

/** The text of each button, in order. */
function buttons(markup: string): string[] {
  return [...markup.matchAll(/<button[^>]*>(.*?)<\/button>/g)].map((m) => m[1]);
}

describe("git line under a repository's error", () => {
  it("stays from the first error until the repository reads fine", () => {
    // Not shown while the first read runs, or after it succeeds.
    expect(gitLineStays(false, "loading", false)).toBe(false);
    expect(gitLineStays(false, "ok", false)).toBe(false);
    // An error shows it, and a retry keeps it (a picker may be open).
    expect(gitLineStays(false, "error", false)).toBe(true);
    expect(gitLineStays(true, "loading", false)).toBe(true);
    expect(gitLineStays(true, "error", false)).toBe(true);
    // A read that succeeds removes it.
    expect(gitLineStays(true, "ok", false)).toBe(false);
  });

  it("stays after a read that succeeds while it holds a change or its error", () => {
    expect(gitLineStays(true, "ok", true)).toBe(true);
    // Holding never brings back a line that isn't shown.
    expect(gitLineStays(false, "ok", true)).toBe(false);
  });
});

describe("git line", () => {
  it("shows nothing while it loads", () => {
    expect(line(null)).toBe('<div class="git-line"></div>');
  });

  it("names the git found and its version, and offers a change", () => {
    const markup = line(found);
    expect(markup).toContain("git version 2.54.0 · /opt/homebrew/bin/git");
    expect(buttons(markup)).toEqual(["Change git…"]);
  });

  it("sits in the start screen's corner only while a git works", () => {
    const cornered = (info: GitInfo | null) =>
      renderToStaticMarkup(
        <GitLineView info={info} problem={null} busy={false} onChange={nothing} onAutomatic={nothing} corner />,
      );
    expect(cornered(found)).toContain("git-line-corner");
    expect(cornered(null)).not.toContain("git-line-corner");
    expect(cornered({ ...found, git: null, error: "no git" })).not.toContain("git-line-corner");
    expect(cornered({ ...found, error: "the chosen git is gone" })).not.toContain("git-line-corner");
    expect(line(found)).not.toContain("git-line-corner");
  });

  it("offers the automatic git again after a choice", () => {
    const markup = line({ ...found, chosen: true });
    expect(buttons(markup)).toEqual(["Change git…", "Use automatic"]);
  });

  it("says why no git can be used, and still offers a change", () => {
    const why = "ClueDiff needs git 2.45 or newer: /usr/bin/git is older";
    const markup = line({ chosen: true, canChoose: true, git: null, error: why });
    expect(markup).toContain(`<p class="error">${why}</p>`);
    expect(markup).not.toContain("muted path");
    expect(buttons(markup)).toEqual(["Change git…", "Use automatic"]);
  });

  it("offers no change where choosing isn't available (Windows)", () => {
    const markup = line({ ...found, canChoose: false });
    expect(markup).toContain("git version 2.54.0");
    expect(buttons(markup)).toEqual([]);
    expect(markup).not.toContain("git-actions");
  });

  it("leaves only the change once the repository reads again", () => {
    const after = (problem: string | null, busy = false) =>
      renderToStaticMarkup(
        <GitLineView
          info={{ ...found, chosen: true, error: "the chosen git is gone" }}
          problem={problem}
          busy={busy}
          onChange={nothing}
          onAutomatic={nothing}
          onDismiss={nothing}
        />,
      );
    const refused = after("it is too old");
    expect(refused).toContain('<p class="error">it is too old</p>');
    expect(refused).not.toContain("the chosen git is gone");
    expect(refused).not.toContain("muted path");
    expect(buttons(refused)).toEqual(["Change git…", "Dismiss"]);
    // It can be dismissed even if git was never known.
    const unknown = renderToStaticMarkup(
      <GitLineView info={null} problem="no answer" busy={false} onChange={nothing} onAutomatic={nothing} onDismiss={nothing} />,
    );
    expect(buttons(unknown)).toEqual(["Dismiss"]);
    // While the picker is still open there is nothing to dismiss.
    expect(buttons(after(null, true))).toEqual(["Change git…"]);
  });

  it("shows a failed change and waits during one", () => {
    expect(line(found, "it is too old")).toContain('<p class="error">it is too old</p>');
    expect(line(found, null, true)).toMatch(/<button[^>]*disabled[^>]*>Change git…/);
  });
});
