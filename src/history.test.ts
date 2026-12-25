import { describe, expect, it } from "vitest";
import type { Branch, BranchBase, Commit, MergedBranch, Worktree } from "./backend";
import {
  HISTORY_PAGE,
  NOTHING_LABEL,
  addPage,
  backLabel,
  badgeText,
  commitOptions,
  commitSides,
  forkWords,
  evenBase,
  folderChangesText,
  folderChangesTitle,
  folderOf,
  fullDate,
  graphLanes,
  historyRevs,
  isBranchRev,
  mergedNote,
  namesByCommit,
  onlyText,
  readBases,
  withBase,
  keepsLaterPages,
  mergeText,
  nextPage,
  shownOption,
  shownRev,
  sideRow,
  UNCOMMITTED_KEY,
  tailMatches,
  tailRequest,
  relativeDate,
  samePage,
} from "./history";
import { branchLabel, isTrunk } from "./compare";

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

  it("tags merged branches, the opened worktree's too", () => {
    const merged = new Map<string, MergedBranch>([
      ["refs/heads/feat", { refname: "refs/heads/feat", into: "refs/heads/main", squashed: true, unclear: false }],
    ]);
    const revs = historyRevs([worktree({ branch: "feat", opened: true })], branches, merged);
    expect(revs.map((r) => [r.key, r.tags])).toEqual([
      ["refs/heads/feat", ["opened", "merged"]],
      ["refs/heads/main", ["current"]],
      ["refs/remotes/origin/main", []],
    ]);
  });

  it("doesn't tag a branch that may never have been merged", () => {
    const unclear = new Map<string, MergedBranch>([
      ["refs/heads/feat", { refname: "refs/heads/feat", into: "refs/heads/main", squashed: false, unclear: true }],
    ]);
    const revs = historyRevs([worktree({ branch: "feat", opened: true })], branches, unclear);
    expect(revs[0]).toMatchObject({ key: "refs/heads/feat", tags: ["opened"] });
  });
});

describe("branch names and notes", () => {
  it("names a branch without its ref prefix", () => {
    expect(branchLabel("refs/heads/feat/x")).toBe("feat/x");
    expect(branchLabel("refs/remotes/origin/main")).toBe("origin/main");
  });

  it("knows the trunks", () => {
    expect(isTrunk("refs/heads/main")).toBe(true);
    expect(isTrunk("refs/remotes/origin/master")).toBe(true);
    expect(isTrunk("refs/heads/feat/main")).toBe(false);
    expect(isTrunk("refs/remotes/origin/team/main")).toBe(false);
    expect(isTrunk("c".repeat(40))).toBe(false);
  });

  const rev = (key: string, commit: string, group: "Worktrees" | "Local branches" = "Local branches") => ({
    key,
    label: branchLabel(key),
    group,
    tags: [],
    commit,
  });
  const revs = [rev("refs/heads/feat", "a"), rev("refs/heads/main", "a"), rev("refs/heads/old", "b")];

  it("tells branches from detached worktrees, whatever their group", () => {
    expect(isBranchRev(rev("refs/heads/main", "a", "Worktrees"))).toBe(true);
    expect(isBranchRev(rev("refs/remotes/origin/main", "a"))).toBe(true);
    expect(isBranchRev(rev("c".repeat(40), "c", "Worktrees"))).toBe(false);
  });

  it("notes a merged branch", () => {
    const merged = new Map<string, MergedBranch>([
      ["refs/heads/old", { refname: "refs/heads/old", into: "refs/remotes/origin/main", squashed: false, unclear: false }],
      ["refs/heads/feat", { refname: "refs/heads/feat", into: "refs/heads/main", squashed: true, unclear: false }],
      ["refs/heads/new", { refname: "refs/heads/new", into: "refs/heads/main", squashed: false, unclear: true }],
    ]);
    expect(mergedNote(rev("refs/heads/new", "b"), merged)).toBe("No commits that main doesn't have.");
    // A base chosen by hand or found says more; a merged branch keeps its note.
    expect(mergedNote(rev("refs/heads/new", "b"), merged, true)).toBeNull();
    expect(mergedNote(revs[2], merged, true)).toBe("Merged into origin/main: all its commits are there.");
    expect(mergedNote(revs[2], merged)).toBe("Merged into origin/main: all its commits are there.");
    expect(mergedNote(revs[0], merged)).toBe("Squash-merged into main: all its changes are there.");
    expect(mergedNote(revs[1], merged)).toBeNull();
  });

  it("starts a branch with no commits of its own at the trunk it sits on", () => {
    expect(evenBase(revs[0], revs)).toEqual({
      base: "refs/heads/main",
      fork: "a",
      synced: false,
      only: [],
      more: false,
    });
    // Not `main` itself, nor a branch elsewhere.
    expect(evenBase(revs[1], revs)).toBeNull();
    expect(evenBase(revs[2], revs)).toBeNull();
    // `main` opened in a folder is listed under "Worktrees", and still
    // `main`; a detached commit is no trunk, but can sit on one.
    const onMain = rev("refs/heads/main", "w", "Worktrees");
    expect(evenBase(rev("refs/heads/x", "w"), [onMain])?.base).toBe("refs/heads/main");
    expect(evenBase(rev("refs/heads/x", "w"), [rev("w", "w", "Worktrees")])).toBeNull();
    expect(evenBase(rev("w", "w", "Worktrees"), [onMain])?.base).toBe("refs/heads/main");
    const both = [rev("refs/remotes/origin/main", "a"), rev("refs/heads/main", "a")];
    expect(evenBase(revs[0], both)?.base).toBe("refs/heads/main");
  });

  it("words the fork point and the commits only on the branch", () => {
    const base = (only: number, more = false, synced = false): BranchBase => ({
      base: "refs/heads/main",
      fork: "f",
      synced,
      only: Array.from({ length: only }, (_, i) => String(i)),
      more,
    });
    expect(forkWords(base(1))).toBe("Branched from");
    expect(forkWords(base(1, false, true))).toBe("Last synced with");
    expect(onlyText(base(1))).toBe("1 commit only on this branch");
    expect(onlyText(base(3))).toBe("3 commits only on this branch");
    expect(onlyText(base(10_000, true))).toBe("10,000+ commits only on this branch");
  });
});

describe("the names on a row", () => {
  const rev = (key: string, commit = "a") => ({ key, label: key, group: "Local branches" as const, tags: [], commit });
  const shown = (revs: ReturnType<typeof rev>[], key?: string, named?: string) => {
    const row = namesByCommit(revs, key, named).get("a");
    return (
      row && {
        names: row.names.map((n) => [n.label, n.twins.length > 0 && "cloud", n.shown && "shown"].filter(Boolean).join(" ")),
        more: row.more,
        all: row.all,
      }
    );
  };
  const feat = rev("refs/heads/fix/long");
  const main = rev("refs/heads/main");
  const originMain = rev("refs/remotes/origin/main");

  it("puts the shown branch first, then the one A names, then local before remote, two at most", () => {
    const others = [rev("refs/remotes/origin/release"), rev("refs/heads/a-first")];
    expect(shown([...others, main, originMain, feat], feat.key, main.key)).toEqual({
      names: ["fix/long shown", "main cloud"],
      more: ["a-first", "origin/release"],
      all: "fix/long (shown), main, origin/main, a-first, origin/release",
    });
  });

  it("joins a branch and its remote copy only at the same commit", () => {
    expect(shown([main, originMain])?.names).toEqual(["main cloud"]);
    expect(shown([feat, originMain, rev("refs/heads/main", "b")], feat.key)?.names).toEqual([
      "fix/long shown",
      "origin/main",
    ]);
    // The same name after the remote's only: "origin/x/main" is no copy of "main".
    expect(shown([main, rev("refs/remotes/origin/x/main")])?.names).toEqual(["main", "origin/x/main"]);
  });

  it("keeps the remote copy apart when it is the branch shown", () => {
    expect(shown([main, originMain], originMain.key)?.names).toEqual(["origin/main shown", "main"]);
  });

  it("knows the branch A names by its remote copy too", () => {
    const row = shown([rev("refs/heads/a"), main, originMain, feat], feat.key, originMain.key);
    expect(row?.names).toEqual(["fix/long shown", "main cloud"]);
  });

  it("has no name for a detached commit, and shows no hidden characters", () => {
    expect(shown([rev("a".repeat(40), "a")])).toBeUndefined();
    expect(shown([rev("refs/heads/a\u202Eb")])?.all).toBe("a⟨U+202E⟩b");
  });
});

describe("the shown branch's folder", () => {
  const worktree = (w: Partial<Worktree>): Worktree => ({
    path: "/r",
    head: null,
    branch: null,
    main: false,
    opened: false,
    ...w,
  });
  const main = worktree({ branch: "main", main: true, head: "m", path: "/r" });
  const feat = worktree({ branch: "feat", opened: true, head: "f", path: "/work/feat" });
  const rev = (key: string, commit: string) => ({ key, label: key, group: "Local branches" as const, tags: [], commit });
  const revs = [rev("refs/heads/feat", "f"), rev("refs/heads/main", "m"), rev("refs/heads/free", "x")];
  const some = { kind: "some", count: 2 } as const;
  const none = { kind: "none" } as const;

  it("is the worktree the branch is checked out in, opened or not", () => {
    expect(folderOf(revs[0], [main, feat])).toBe(feat);
    expect(folderOf(revs[1], [main, feat])).toBe(main);
    expect(folderOf(revs[2], [main, feat])).toBeNull();
    expect(folderOf(undefined, [main])).toBeNull();
  });

  it("is the opened one for a detached commit, not another at the same commit", () => {
    const other = worktree({ branch: null, opened: false, head: "d", path: "/other" });
    const opened = worktree({ branch: null, opened: true, head: "d", path: "/opened" });
    expect(folderOf(rev("d", "d"), [other, opened])).toBe(opened);
  });

  it("falls back to the first branch when the picked one is gone", () => {
    expect(shownRev(revs, "refs/heads/main")).toBe(revs[1]);
    expect(shownRev(revs, "refs/heads/gone")).toBe(revs[0]);
    expect(shownRev([], null)).toBeUndefined();
  });

  it("puts a side on the uncommitted row when there is one, else on the last commit", () => {
    const b = { kind: "worktree", path: "/work/feat" } as const;
    const row = (changes: Parameters<typeof sideRow>[4]) => sideRow(b, revs, [main, feat], feat, changes);
    expect(row(some)).toBe(UNCOMMITTED_KEY);
    expect(row({ kind: "error", error: "x" })).toBe(UNCOMMITTED_KEY);
    expect(row(none)).toBe("f");
    // Not known yet: no badge that would then move.
    expect(row({ kind: "unknown" })).toBeNull();
    // Another branch's folder: at its last commit, whatever this one holds.
    expect(sideRow({ kind: "worktree", path: "/r" }, revs, [main, feat], feat, some)).toBe("m");
  });

  it("puts a branch or a commit on its row, and nothing on none", () => {
    const at = (side: Parameters<typeof sideRow>[0]) => sideRow(side, revs, [main, feat], feat, some);
    expect(at({ kind: "rev", rev: "refs/heads/main" })).toBe("m");
    expect(at({ kind: "rev", rev: "abc" })).toBe("abc");
    expect(at({ kind: "empty" })).toBeNull();
    expect(at(undefined)).toBeNull();
  });

  it("words the row, its tooltip and the badges", () => {
    expect(folderChangesText({ kind: "some", count: 1 })).toBe("1 file · not committed yet");
    expect(folderChangesText(some)).toBe("2 files · not committed yet");
    const failed = { kind: "error", error: "no git" } as const;
    expect(folderChangesText(failed)).toBe("Couldn't check for changes");
    const title = "Changes in feat that aren't in a commit yet. Click to compare them with the last commit.";
    expect(folderChangesTitle(feat, some)).toBe(title);
    expect(folderChangesTitle(feat, failed)).toBe(`${title}\nCouldn't check for changes: no git`);
    expect(badgeText(true, true, true)).toBe("A and B are both this commit");
    expect(badgeText(true, false, true)).toBe("A is this commit");
    expect(badgeText(false, true, true)).toBe("B is here");
    expect(badgeText(false, false, true)).toBeNull();
  });
});

describe("bases chosen by hand", () => {
  it("reads only what is well formed", () => {
    expect(readBases(null)).toEqual({});
    expect(readBases("not json")).toEqual({});
    expect(readBases("[1]")).toEqual({});
    expect(readBases('{"/r": {"refs/heads/a": "refs/heads/b", "x": 1}, "/s": 2}')).toEqual({
      "/r": { "refs/heads/a": "refs/heads/b" },
    });
  });

  it("sets a base, and goes back to automatic", () => {
    const one = withBase({}, "/r", "refs/heads/a", "refs/heads/b");
    expect(one).toEqual({ "/r": { "refs/heads/a": "refs/heads/b" } });
    const two = withBase(one, "/r", "refs/heads/c", "refs/heads/main");
    expect(Object.keys(two["/r"])).toEqual(["refs/heads/a", "refs/heads/c"]);
    expect(withBase(withBase(two, "/r", "refs/heads/a", null), "/r", "refs/heads/c", null)).toEqual({});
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

  it("is another page when a shallow clone's cut moved, at the end of the first page", () => {
    // Codex review of PR #54: the same ids, but "b" is no longer where the clone was cut.
    const cut = [commit("a"), { ...commit("b"), shallow: true }];
    expect(samePage(cut, [commit("a"), commit("b")])).toBe(false);
    expect(samePage(cut, [commit("a"), { ...commit("b"), shallow: true }])).toBe(true);
  });
});

describe("keepsLaterPages", () => {
  const first = [commit("a"), commit("b")];
  const kept = { repo: "repo-1", rev: "refs/heads/main", base: first, pages: { commits: [...first, commit("c")] } };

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

  it("drops them on a Refresh when a kept commit is where a shallow clone was cut", () => {
    // Codex review of PR #54, round 2: a cut inside the later pages can move unseen.
    const cut = { ...kept, pages: { commits: [...first, { ...commit("c"), shallow: true }] } };
    expect(keepsLaterPages(cut, "repo-1", "refs/heads/main", [commit("a"), commit("b")])).toBe(false);
    // Until a Refresh, nothing changes.
    expect(keepsLaterPages(cut, "repo-1", "refs/heads/main", first)).toBe(true);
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

  it("refuses a list whose last kept commit is no longer where a shallow clone was cut", () => {
    // Codex review of PR #54: a full kept page ending at the cut ("more" is true), fetched deeper.
    const kept = pages(["a", "b", "c"], true);
    kept.commits[2] = { ...kept.commits[2], shallow: true };
    expect(tailMatches(kept, [commit("c"), commit("d")])).toBe(false);
    expect(tailMatches(kept, [{ ...commit("c"), shallow: true }])).toBe(true);
  });
});

describe("git graph", () => {
  it("is as wide as the widest row, from 1 to 6 lanes", () => {
    expect([0, 1, 4, 6, 7, 30].map(graphLanes)).toEqual([1, 1, 4, 6, 6, 6]);
  });

  it("names a merge in the tooltip", () => {
    expect(mergeText(commit("c", ["a"]))).toBeNull();
    expect(mergeText(commit("c"))).toBeNull();
    expect(mergeText(commit("m", ["a", "b"]))).toBe("Merge of 2 parents");
    expect(mergeText(commit("o", ["a", "b", "c"]))).toBe("Merge of 3 parents");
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
