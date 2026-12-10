/**
 * What the repo tabs render for screen readers, the pointer and the keyboard
 * (T170). Rendered to HTML, without a browser, as in ui/components.test.tsx;
 * which tab a key shows is tested in repoTabs.test.ts.
 */
import { createRef } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { PickedRepo, RepoId } from "./backend";
import { RepoTabRow } from "./RepoTabRow";

const repo = (n: number, path: string): PickedRepo => ({ id: `repo-${n}` as RepoId, path });
const tabs = [repo(1, "/work/cluediff"), repo(2, "/work/notes-app"), repo(3, "/work/api")];

function render(shown: RepoId | null, mac = true, list: PickedRepo[] = tabs): string {
  return renderToStaticMarkup(
    <RepoTabRow
      tabs={list}
      shown={shown}
      mac={mac}
      tabId={(id) => `tab-${id}`}
      panelId={(id) => `panel-${id}`}
      onShow={() => {}}
      onClose={() => {}}
      rowRef={createRef<HTMLDivElement>()}
    />,
  );
}

/** Each element with `role`, as its opening tag. */
const tags = (markup: string, role: string) => [...markup.matchAll(new RegExp(`<[^>]*role="${role}"[^>]*>`, "g"))].map((m) => m[0]);

describe("RepoTabRow", () => {
  it("is a tab list named Repositories, one tab per repository, named after its folder", () => {
    const markup = render("repo-2" as RepoId);
    expect(markup).toContain('role="tablist" aria-label="Repositories"');
    expect(tags(markup, "tab")).toHaveLength(3);
    for (const name of ["cluediff", "notes-app", "api"]) {
      expect(markup).toContain(`<span class="repo-tab-label">${name}</span>`);
    }
  });

  it("selects the tab shown, which alone is the Tab stop and points to its panel", () => {
    const shownTabs = tags(render("repo-2" as RepoId), "tab");
    expect(shownTabs.map((t) => /aria-selected="(\w+)"/.exec(t)?.[1])).toEqual(["false", "true", "false"]);
    expect(shownTabs.map((t) => /tabindex="(-?\d)"/.exec(t)?.[1])).toEqual(["-1", "0", "-1"]);
    expect(shownTabs[1]).toContain('aria-controls="panel-repo-2"');
    expect(shownTabs[0]).not.toContain("aria-controls");
  });

  it("gives the full path and the tab's shortcut in the tooltip", () => {
    expect(render("repo-1" as RepoId, true)).toContain('title="/work/notes-app (⌘2)"');
    expect(render("repo-1" as RepoId, false)).toContain('title="/work/notes-app (Ctrl+2)"');
  });

  it("has a close button per tab, named, outside the Tab order", () => {
    const markup = render("repo-1" as RepoId);
    const closes = [...markup.matchAll(/<button[^>]*class="repo-tab-close"[^>]*>/g)].map((m) => m[0]);
    expect(closes).toHaveLength(3);
    expect(closes[1]).toContain('aria-label="Close notes-app"');
    for (const close of closes) expect(close).toContain('tabindex="-1"');
    // Only tabs in the tab list: each tab's wrapper is presentational.
    expect(tags(markup, "presentation")).toHaveLength(3);
  });

  it("shows a folder name that isn't plain text as the app shows paths", () => {
    const markup = render("repo-9" as RepoId, true, [repo(9, "/work/a‮b")]);
    expect(markup).not.toContain("‮");
  });

  it("renders nothing without tabs", () => {
    expect(render(null, true, [])).toBe("");
  });
});
