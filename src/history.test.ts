import { describe, expect, it } from "vitest";
import type { Branch, Commit, Worktree } from "./backend";
import {
  HISTORY_PAGE,
  NOTHING_LABEL,
  addPage,
  backLabel,
  commitOptions,
  commitSides,
  fullDate,
  historyRevs,
  keepsLaterPages,
  nextPage,
  shownOption,
  tailMatches,
  tailRequest,
  relativeDate,
  samePage,
} from "./history";

const commit = (id: string, parents: string[] = [], summary = `Commit ${id}`): Commit => ({
  id: id.padEnd(40, "0"),
  shortId: id.padEnd(7, "0").slice(0, 7),
  author: "Elisa",
  date: "2026-12-06T10:00:00+01:00",
  summary,
  parents: parents.map((p) => p.padEnd(40, "0")),
  shallow: false,
});

describe("commitSides", () => {
  it("compares a commit with its first parent, also for a merge", () => {
    expect(commitSides(commit("b", ["a"]))).toEqual({
      a: { kind: "rev", rev: "a".padEnd(40, "0") },
      b: { kind: "rev", rev: "b".padEnd(40, "0") },
    });
    expect(commitSides(commit("m", ["a", "f"])).a).toEqual({ kind: "rev", rev: "a".padEnd(40, "0") });
  });

  it("compares a first commit with no files at all", () => {
    expect(commitSides(commit("a")).a).toEqual({ kind: "empty" });
  });
});

describe("commitOptions", () => {
  it("names B by its short id and summary, A by its parent's", () => {
    const parent = commit("a1", [], "Add login");
    const { a, b } = commitOptions(commit("b2", ["a1"], "Fix login"), parent);
    expect(b).toMatchObject({ key: `rev:${"b2".padEnd(40, "0")}`, label: "b200000 Fix login", group: "Commits" });
    expect(a).toMatchObject({ key: `rev:${"a1".padEnd(40, "0")}`, label: "a100000 Add login", group: "Commits" });
  });

  it("names a parent not in the list by its short id", () => {
    expect(commitOptions(commit("b2", ["a1"]), undefined).a.label).toBe("a100000");
    // A parent that isn't the first one doesn't count.
    expect(commitOptions(commit("b2", ["a1"]), commit("c3")).a.label).toBe("a100000");
  });

  it("gives a first commit the empty side as A", () => {
    const { a } = commitOptions(commit("a1"), undefined);
    expect(a).toMatchObject({ key: "empty", label: NOTHING_LABEL, side: { kind: "empty" } });
  });

  it("shows hidden characters of a summary", () => {
    expect(commitOptions(commit("b2", [], "a‮b"), undefined).b.label).toBe("b200000 a⟨U+202E⟩b");
  });
});

describe("backLabel", () => {
  it("names the pair the button brings back", () => {
    const side = (label: string) => ({ key: label, label, group: "Local branches" as const, side: { kind: "empty" as const }, tags: [] });
    expect(backLabel(side("main"), side("agent/fix-login · cluediff-agent"))).toBe(
      "Back to main → agent/fix-login · cluediff-agent",
    );
    expect(backLabel(undefined, side("main"))).toBe("Back to — → main");
  });
});

describe("shownOption", () => {
  const side = (key: string) => ({ key, label: key, group: "Local branches" as const, side: { kind: "empty" as const }, tags: [] });
  const options = [side("main"), side("topic")];
  const picked = { ...side("rev:abc"), group: "Commits" as const };

  it("shows the chosen option, a clicked commit's included", () => {
    expect(shownOption("topic", null, options, "main")?.key).toBe("topic");
    expect(shownOption("rev:abc", picked, options, "main")?.key).toBe("rev:abc");
  });

  it("falls back to the default when the choice is gone", () => {
    // "topic" deleted, then Refresh: "Back to …" names main, as the click restores it.
    expect(shownOption("topic", null, [side("main")], "main")?.key).toBe("main");
    expect(shownOption(null, null, options, "main")?.key).toBe("main");
    expect(shownOption("gone", null, options, null)).toBeUndefined();
  });
});

describe("historyRevs", () => {
  const worktree = (over: Partial<Worktree>): Worktree => ({
    path: "/r",
    head: "h".repeat(40),
    branch: "main",
    main: true,
    opened: false,
    ...over,
  });
  const branch = (name: string, remote = false, current = false): Branch => ({
    name,
    refname: remote ? `refs/remotes/${name}` : `refs/heads/${name}`,
    commit: "c".repeat(40),
    remote,
    current,
  });
  const branches = [branch("main", false, true), branch("feat"), branch("origin/main", true)];

  it("lists the opened worktree's branch first, then local and remote branches", () => {
    const revs = historyRevs(
      [worktree({}), worktree({ path: "/r-feat", branch: "feat", main: false, opened: true })],
      branches,
    );
    expect(revs.map((r) => [r.key, r.label, r.group])).toEqual([
      ["refs/heads/feat", "feat", "Worktrees"],
      ["refs/heads/main", "main", "Local branches"],
      ["refs/remotes/origin/main", "origin/main", "Remote branches"],
    ]);
    expect(revs[0].tags).toEqual(["opened"]);
    expect(revs[1].tags).toEqual(["current"]);
  });

  it("lists a detached HEAD by its commit, and falls back to the main worktree", () => {
    const revs = historyRevs([worktree({ branch: null })], branches);
    expect(revs[0]).toMatchObject({ key: "h".repeat(40), label: "detached at hhhhhhh" });
    expect(revs).toHaveLength(4);
  });

  it("has no HEAD to list in a repository without commits", () => {
    expect(historyRevs([worktree({ head: null, branch: "main" })], [])).toEqual([]);
  });
});

describe("pages", () => {
  it("asks for later pages from the first page's newest commit", () => {
    const empty = { rev: "refs/heads/main", commits: [], more: true };
    expect(nextPage(empty)).toEqual({ rev: "refs/heads/main", skip: 0 });
    const full = Array.from({ length: HISTORY_PAGE }, (_, i) => commit(`c${i}`));
    const one = addPage(empty, full);
    expect(one.more).toBe(true);
    expect(nextPage(one)).toEqual({ rev: full[0].id, skip: HISTORY_PAGE });
    const two = addPage(one, full.slice(0, 3));
    expect(two.commits).toHaveLength(HISTORY_PAGE + 3);
    expect(two.more).toBe(false);
  });
});

describe("samePage", () => {
  it("compares the commits' ids in order", () => {
    const page = [commit("a"), commit("b")];
    expect(samePage(page, [commit("a"), commit("b")])).toBe(true);
    expect(samePage(page, [commit("b"), commit("a")])).toBe(false);
    expect(samePage(page, [commit("c"), commit("a"), commit("b")])).toBe(false);
  });
});

describe("keepsLaterPages", () => {
  const first = [commit("a"), commit("b")];
  const kept = { repo: "repo-1", rev: "refs/heads/main", base: first };

  it("keeps them for the same repository, branch and first page", () => {
    expect(keepsLaterPages(kept, "repo-1", "refs/heads/main", first)).toBe(true);
    // A Refresh that found the same commits.
    expect(keepsLaterPages(kept, "repo-1", "refs/heads/main", [commit("a"), commit("b")])).toBe(true);
  });

  it("drops them for another repository or branch, even with the same first page", () => {
    expect(keepsLaterPages(kept, "repo-2", "refs/heads/main", first)).toBe(false);
    expect(keepsLaterPages(kept, "repo-1", "refs/heads/feat", first)).toBe(false);
  });

  it("drops them when the first page changed", () => {
    expect(keepsLaterPages(kept, "repo-1", "refs/heads/main", [commit("n"), commit("a")])).toBe(false);
  });
});

describe("tailRequest and tailMatches", () => {
  const pages = (ids: string[], more: boolean) => ({ rev: "refs/heads/main", commits: ids.map((id) => commit(id)), more });

  it("asks for the last loaded commit and the one after, from the pinned commit", () => {
    expect(tailRequest(pages(["a", "b", "c"], true))).toEqual({ rev: commit("a").id, skip: 2, limit: 2 });
  });

  it("accepts a list that still ends the same way", () => {
    expect(tailMatches(pages(["a", "b", "c"], true), [commit("c"), commit("d")])).toBe(true);
    expect(tailMatches(pages(["a", "b", "c"], false), [commit("c")])).toBe(true);
    // More was expected, but the history now ends there: the next page finds nothing.
    expect(tailMatches(pages(["a", "b", "c"], true), [commit("c")])).toBe(true);
  });

  it("refuses a history cut shorter, fetched deeper or rewritten", () => {
    // A shallow clone cut shorter: the last loaded commit is gone.
    expect(tailMatches(pages(["a", "b", "c"], false), [])).toBe(false);
    // Fetched deeper: something follows a list that had ended.
    expect(tailMatches(pages(["a", "b", "c"], false), [commit("c"), commit("d")])).toBe(false);
    // Rewritten: another commit at that place.
    expect(tailMatches(pages(["a", "b", "c"], true), [commit("x"), commit("y")])).toBe(false);
  });
});

describe("relativeDate", () => {
  const now = Date.parse("2026-12-06T12:00:00Z");
  const ago = (ms: number) => new Date(now - ms).toISOString();
  const MIN = 60_000;
  const HOUR = 60 * MIN;
  const DAY = 24 * HOUR;

  it("reads short", () => {
    expect(relativeDate(ago(30_000), now)).toBe("just now");
    expect(relativeDate(ago(5 * MIN), now)).toBe("5 min ago");
    expect(relativeDate(ago(3 * HOUR + 59 * MIN), now)).toBe("3 h ago");
    expect(relativeDate(ago(DAY), now)).toBe("1 day ago");
    expect(relativeDate(ago(6 * DAY), now)).toBe("6 days ago");
    expect(relativeDate(ago(7 * DAY), now)).toBe("1 week ago");
    expect(relativeDate(ago(29 * DAY), now)).toBe("4 weeks ago");
    expect(relativeDate(ago(60 * DAY), now)).toBe("2 months ago");
    expect(relativeDate(ago(400 * DAY), now)).toBe("1 year ago");
    expect(relativeDate(ago(800 * DAY), now)).toBe("2 years ago");
  });

  it("reads a future date as now, and a bad one as nothing", () => {
    expect(relativeDate(ago(-HOUR), now)).toBe("just now");
    expect(relativeDate("not a date", now)).toBe("");
  });

  it("takes git's offsets", () => {
    expect(relativeDate("2026-12-06T10:00:00-01:00", now)).toBe("1 h ago");
  });
});

describe("fullDate", () => {
  it("writes day, month, year and time", () => {
    expect(fullDate("2026-12-06T10:00:00+01:00")).toMatch(/^\d{1,2} \w{3} \d{4}, \d{2}:\d{2}$/);
    expect(fullDate("not a date")).toBe("not a date");
  });
});
