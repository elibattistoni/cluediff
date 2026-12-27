import { describe, expect, it } from "vitest";
import type { ChangeKind, ChangedFile, ComparisonId, FileId, FolderEntry, FolderId, FolderListing } from "./backend";
import {
  CUT_SHORT_NOTE,
  type FolderNode,
  type FolderState,
  LOADING_NOTE,
  type Listed,
  type TreeNode,
  buildTree,
  findUnchanged,
  finishListing,
  keptToRelist,
  filesInOrder,
  firstFile,
  folderIdsOf,
  foldersToList,
  ID_TOO_LONG,
  listingPending,
  MAX_FOLDERS_PER_CALL,
  MAX_ID_BYTES_PER_CALL,
  nextBatch,
  openedFor,
  outermostFirst,
  retryListing,
  shownListings,
  startListing,
  toggleClosed,
  toggleOpened,
  visibleRows,
} from "./fileTree";
import { cpuMs } from "./testing/cpuMs";

function file(path: string, kind: ChangeKind = "modified", oldPath: string | null = null): ChangedFile {
  return { kind, id: (oldPath ? `${oldPath}\0${path}` : path) as FileId, path, oldPath };
}

/** The tree as text: folders end in `/`, children indented two spaces. */
function outline(nodes: readonly TreeNode[], indent = ""): string[] {
  return nodes.flatMap((node) =>
    node.type === "folder"
      ? [`${indent}${node.name}/ (${node.fileCount})`, ...outline(node.children, `${indent}  `)]
      : node.type === "file"
        ? [`${indent}${node.file.path.split("/").pop()}`]
        : node.type === "unchanged"
          ? [`${indent}= ${node.name}`]
          : node.type === "note"
            ? [`${indent}! ${node.text}`]
            : [`${indent}~ ${node.name} [${node.sides.join("")}]`],
  );
}

describe("buildTree", () => {
  it("groups files by folder, folders first, by name", () => {
    const tree = buildTree([
      file("README.md"),
      file("src/ui/Tree.tsx", "added"),
      file("src/App.tsx"),
      file("src/ui/Badge.tsx"),
      file("docs/design.md"),
      file("src/main.tsx"),
    ]);
    expect(outline(tree)).toEqual([
      "docs/ (1)",
      "  design.md",
      "src/ (4)",
      "  ui/ (2)",
      "    Badge.tsx",
      "    Tree.tsx",
      "  App.tsx",
      "  main.tsx",
      "README.md",
    ]);
  });

  it("merges a chain of folders that each hold only one folder", () => {
    const tree = buildTree([
      file("src-tauri/src/git/ignore.rs"),
      file("src-tauri/src/git/limit.rs", "added"),
      file("a/b/c.txt"),
      file("a/d/e.txt"),
    ]);
    expect(outline(tree)).toEqual([
      "a/ (2)",
      "  b/ (1)",
      "    c.txt",
      "  d/ (1)",
      "    e.txt",
      "src-tauri/src/git/ (2)",
      "  ignore.rs",
      "  limit.rs",
    ]);
    const merged = tree[1];
    expect(merged.type === "folder" && [merged.key, merged.path, merged.paths]).toEqual([
      "d:src-tauri/src/git",
      "src-tauri/src/git",
      ["src-tauri", "src-tauri/src", "src-tauri/src/git"],
    ]);
  });

  it("doesn't merge a folder that also holds files", () => {
    expect(outline(buildTree([file("a/x.txt"), file("a/b/y.txt")]))).toEqual([
      "a/ (2)",
      "  b/ (1)",
      "    y.txt",
      "  x.txt",
    ]);
  });

  it("orders names as people read them: case ignored, numbers by value", () => {
    const tree = buildTree([file("file10.txt"), file("File2.txt"), file("apple.txt")]);
    expect(outline(tree)).toEqual(["apple.txt", "File2.txt", "file10.txt"]);
  });

  it("splits only on `/`: a `\\` is part of a name (git paths)", () => {
    expect(outline(buildTree([file("a\\b.txt")]))).toEqual(["a\\b.txt"]);
  });

  it("keeps a file and a folder with the same name apart", () => {
    // A was a file `link`, B has a folder `link/` with a file in it.
    const tree = buildTree([file("link", "deleted"), file("link/inner.txt", "added")]);
    expect(tree.map((n) => n.key)).toEqual(["d:link", "f:link"]);
  });

  it("keeps two files with the same label apart, by id", () => {
    const one = { ...file("same.txt"), id: "1" as FileId };
    const two = { ...file("same.txt"), id: "2" as FileId };
    expect(buildTree([two, one]).map((n) => n.key)).toEqual(["f:1", "f:2"]);
  });

  it("puts a renamed file at its new path", () => {
    const tree = buildTree([file("new/name.ts", "renamed", "old/name.ts")]);
    expect(outline(tree)).toEqual(["new/ (1)", "  name.ts"]);
  });

  it("is empty without files", () => {
    expect(buildTree([])).toEqual([]);
    expect(firstFile([])).toBeUndefined();
  });

  it("builds 50,000 paths fast", () => {
    const files: ChangedFile[] = [];
    for (let i = 0; i < 50_000; i++) {
      files.push(file(`src/module${i % 50}/sub${i % 7}/file${i}.ts`));
    }
    let rows: ReturnType<typeof visibleRows> = [];
    const ms = cpuMs(() => (rows = visibleRows(buildTree(files), new Set())));
    console.log(`buildTree + visibleRows, 50,000 files: ${ms.toFixed(0)} ms`);
    expect(rows.length).toBe(50_000 + 1 + 50 + 50 * 7);
    // Generous, so a slow CI machine doesn't fail it; the log has the number.
    expect(ms).toBeLessThan(2000);
  });
});

describe("buildTree with ignored names", () => {
  it("puts ignored names in their folders, after the changed files", () => {
    const tree = buildTree([file("src/app.ts"), file("src/lib/x.ts"), file("README.md")], {
      a: [],
      b: ["dist/", "src/app.log", "src/cache/", "a.env", "logs/z/"],
    });
    expect(outline(tree)).toEqual([
      "logs/ (0)",
      "  ~ z/ [b]",
      "src/ (2)",
      "  lib/ (1)",
      "    x.ts",
      "  app.ts",
      "  ~ cache/ [b]",
      "  ~ app.log [b]",
      "README.md",
      "~ dist/ [b]",
      "~ a.env [b]",
    ]);
  });

  it("says which sides ignore a name", () => {
    const tree = buildTree([], { a: ["dist/", "x.log"], b: ["dist/", "y.log"] });
    expect(outline(tree)).toEqual(["~ dist/ [ab]", "~ x.log [a]", "~ y.log [b]"]);
  });

  it("doesn't show a name again that is a changed file or a folder of changed files", () => {
    // The other side tracks `only.log` (deleted) and files below `build/`.
    const tree = buildTree([file("only.log", "deleted"), file("build/keep.txt")], {
      a: [],
      b: ["build/", "only.log", "other.log"],
    });
    expect(outline(tree)).toEqual(["build/ (1)", "  keep.txt", "only.log", "~ other.log [b]"]);
  });

  it("keeps an ignored folder's row when its path holds only the other side's ignored names", () => {
    // A ignores `build/`; B ignores only `build/debug.log` in it.
    const tree = buildTree([], { a: ["build/"], b: ["build/debug.log"] });
    expect(outline(tree)).toEqual(["build/ (0)", "  ~ debug.log [b]", "~ build/ [a]"]);
    // Below a merged chain too: `x/y` holds a changed file, `x/` is ignored on A.
    const merged = buildTree([file("x/y/z.ts")], { a: ["x/"], b: [] });
    expect(outline(merged)).toEqual(["x/y/ (1)", "  z.ts"]);
  });

  it("doesn't merge a folder that also holds ignored names", () => {
    const tree = buildTree([file("a/b/c.ts")], { a: [], b: ["a/out.o"] });
    expect(outline(tree)).toEqual(["a/ (1)", "  b/ (1)", "    c.ts", "  ~ out.o [b]"]);
  });

  it("is the same tree without ignored names", () => {
    const files = [file("a/b/c.ts"), file("d.ts")];
    expect(buildTree(files, { a: [], b: [] })).toEqual(buildTree(files));
  });

  it("shows ignored rows as disabled leaves, never the first file", () => {
    const tree = buildTree([file("z.ts")], { a: [], b: ["a.log", "dist/"] });
    expect(visibleRows(tree, new Set()).map((r) => [r.key, r.open, r.disabled])).toEqual([
      ["f:z.ts", null, false],
      ["i:dist/", null, true],
      ["i:a.log", null, true],
    ]);
    expect(firstFile(tree)?.path).toBe("z.ts");
    expect(firstFile(buildTree([], { a: [], b: ["a.log"] }))).toBeUndefined();
  });

  it("builds 50,000 paths with 10,000 ignored names fast", () => {
    const files: ChangedFile[] = [];
    for (let i = 0; i < 50_000; i++) {
      files.push(file(`src/module${i % 50}/sub${i % 7}/file${i}.ts`));
    }
    const b: string[] = [];
    for (let i = 0; i < 10_000; i++) b.push(`src/module${i % 50}/build${i}.o`);
    let rows: ReturnType<typeof visibleRows> = [];
    const ms = cpuMs(() => (rows = visibleRows(buildTree(files, { a: [], b }), new Set())));
    console.log(`buildTree + visibleRows, 50,000 files + 10,000 ignored: ${ms.toFixed(0)} ms`);
    expect(rows.length).toBe(60_000 + 1 + 50 + 50 * 7);
    expect(ms).toBeLessThan(2000);
  });
});

describe("visibleRows", () => {
  const tree = buildTree([file("a/b/c.txt"), file("a/d.txt"), file("e.txt")]);

  it("shows every row when no folder is closed, with depth and parent", () => {
    expect(
      visibleRows(tree, new Set()).map((r) => [r.key, r.depth, r.parent, r.open, r.position, r.siblings]),
    ).toEqual([
      ["d:a", 0, null, true, 1, 2],
      ["d:a/b", 1, "d:a", true, 1, 2],
      ["f:a/b/c.txt", 2, "d:a/b", null, 1, 1],
      ["f:a/d.txt", 1, "d:a", null, 2, 2],
      ["f:e.txt", 0, null, null, 2, 2],
    ]);
  });

  it("gives a merged row the key of every folder it stands for", () => {
    const merged = visibleRows(buildTree([file("a/b/c.txt")]), new Set());
    expect(merged.map((r) => r.aliases)).toEqual([["d:a", "d:a/b"], undefined]);
  });

  it("leaves out the rows of a closed folder", () => {
    expect(visibleRows(tree, new Set(["a/b"])).map((r) => [r.key, r.open])).toEqual([
      ["d:a", true],
      ["d:a/b", false],
      ["f:a/d.txt", null],
      ["f:e.txt", null],
    ]);
    expect(visibleRows(tree, new Set(["a"])).map((r) => r.key)).toEqual(["d:a", "f:e.txt"]);
  });
});

describe("closed folders across a Refresh that merges or splits rows", () => {
  const folder = (tree: TreeNode[], key: string) =>
    visibleRows(tree, new Set()).find((r) => r.key === key)?.node as FolderNode;

  it("keeps a folder closed when a Refresh merges it into a chain", () => {
    // `a` holds `b/` and `other`: two rows. The user closes `a`.
    const before = buildTree([file("a/b/leaf.txt"), file("a/other.txt")]);
    const closed = toggleClosed(new Set(), folder(before, "d:a"), false);
    // `a/other.txt` is no longer changed: `a` and `b` merge into `a/b`.
    const after = buildTree([file("a/b/leaf.txt")]);
    expect(visibleRows(after, closed).map((r) => [r.key, r.open])).toEqual([["d:a/b", false]]);
  });

  it("opens a merged row even when an outer folder of it was closed", () => {
    const after = buildTree([file("a/b/leaf.txt")]);
    const closed = toggleClosed(new Set(["a"]), folder(after, "d:a/b"), true);
    expect([...closed]).toEqual([]);
    expect(visibleRows(after, closed).map((r) => r.key)).toEqual(["d:a/b", "f:a/b/leaf.txt"]);
  });

  it("keeps the files hidden when a closed merged row splits", () => {
    const before = buildTree([file("a/b/leaf.txt")]);
    const closed = toggleClosed(new Set(), folder(before, "d:a/b"), false);
    // `a/other.txt` changes too: `a` and `b` become two rows; `b` stays closed.
    const after = buildTree([file("a/b/leaf.txt"), file("a/other.txt")]);
    expect(visibleRows(after, closed).map((r) => [r.key, r.open])).toEqual([
      ["d:a", true],
      ["d:a/b", false],
      ["f:a/other.txt", null],
    ]);
  });
});

describe("filesInOrder", () => {
  it("lists folders' files before the files beside them, as the tree shows them", () => {
    const tree = buildTree([file("a001.txt"), file("a002.txt"), file("z/report.txt"), file("m/n/x.txt")]);
    expect(filesInOrder(tree).map((f) => f.path)).toEqual([
      "m/n/x.txt",
      "z/report.txt",
      "a001.txt",
      "a002.txt",
    ]);
  });
});

describe("firstFile", () => {
  it("is the first file in the tree's order, even inside a closed folder", () => {
    const tree = buildTree([file("z.txt"), file("a/b.txt")]);
    expect(firstFile(tree)?.path).toBe("a/b.txt");
  });
});

/**
 * A listing of B's folder `folder` with these names (a folder's ends in
 * `/`), as the backend gives it: full paths, UTF-8, so an id is the path.
 */
function listed(folder: string, names: string[], cutShort = false): [FolderId, FolderState] {
  const entry = (name: string): FolderEntry => {
    const folderName = name.endsWith("/");
    const path = `${folder ? `${folder}/` : ""}${folderName ? name.slice(0, -1) : name}`;
    return folderName
      ? { kind: "folder", id: path as FolderId, path }
      : { kind: "file", id: path as FileId, path };
  };
  return [
    folder as FolderId,
    {
      status: "ok",
      listing: { folder: folder as FolderId, entries: names.map(entry), cutShort, missing: false, later: false },
    },
  ];
}

describe("folderIdsOf", () => {
  it("cuts a file's id at each /, after the NUL of a rename", () => {
    expect(folderIdsOf(file("a/b/c.ts"))).toEqual(["a", "a/b"]);
    expect(folderIdsOf(file("top.ts"))).toEqual([]);
    expect(folderIdsOf(file("x/new.ts", "renamed", "y/z/old.ts"))).toEqual(["x"]);
    // An id writes other bytes as `\xFF`: the folder's id keeps them.
    const odd = { ...file("d\\xFF/f"), id: "d\\xFF/f" as FileId };
    expect(folderIdsOf(odd)).toEqual(["d\\xFF"]);
  });
});

describe("buildTree under All", () => {
  const files = [file("src/app.ts"), file("src/lib/deep/x.ts", "added")];

  it("adds B's unchanged files among the changed ones, by name, and its other folders", () => {
    const listings = new Map([
      listed("", ["docs/", "src/", "README.md"]),
      listed("src", ["lib/", "b.ts", "z.ts"]),
    ]);
    expect(outline(buildTree(files, undefined, listings))).toEqual([
      "docs/ (0)",
      "src/ (2)",
      // `src/lib` isn't listed yet: it may hold more than `deep`.
      "  lib/ (1)",
      "    deep/ (1)",
      "      x.ts",
      "  app.ts",
      "  = b.ts",
      "  = z.ts",
      "= README.md",
    ]);
  });

  it("merges a folder with its one folder only once its whole listing says so", () => {
    // `src/lib` isn't listed yet: it may hold more than `deep`.
    const listings = new Map([listed("", ["src/"]), listed("src", ["lib/"]), listed("src/lib", ["deep/", "y.ts"])]);
    expect(outline(buildTree(files, undefined, listings))).toEqual([
      "src/ (2)",
      "  lib/ (1)",
      "    deep/ (1)",
      "      x.ts",
      "    = y.ts",
      "  app.ts",
    ]);
    // Listed, and `deep` is all it holds.
    const whole = new Map([listed("", ["src/"]), listed("src", ["lib/"]), listed("src/lib", ["deep/"])]);
    expect(outline(buildTree(files, undefined, whole))).toContain("  lib/deep/ (1)");
    // Cut short: it may hold more.
    const cut = new Map([listed("", ["src/"]), listed("src", ["lib/"]), listed("src/lib", ["deep/"], true)]);
    expect(outline(buildTree(files, undefined, cut))).toEqual([
      "src/ (2)",
      "  lib/ (1)",
      "    deep/ (1)",
      "      x.ts",
      `    ! ${CUT_SHORT_NOTE}`,
      "  app.ts",
    ]);
  });

  it("notes a folder that is loading or failed, and skips one whose parent isn't listed", () => {
    const listings = new Map<FolderId, FolderState>([
      listed("", ["docs/", "src/"]),
      ["docs" as FolderId, { status: "loading" }],
      ["src" as FolderId, { status: "error", error: "took too long" }],
      listed("nope/deeper", ["x.ts"]),
    ]);
    expect(outline(buildTree([], undefined, listings))).toEqual([
      "docs/ (0)",
      `  ! ${LOADING_NOTE}`,
      "src/ (0)",
      "  ! Couldn't list this folder: took too long",
    ]);
  });

  it("keeps an ignored folder B has as one folder row", () => {
    const listings = new Map([listed("", ["dist/"])]);
    expect(outline(buildTree([], { a: ["dist/"], b: [] }, listings))).toEqual(["dist/ (0)"]);
  });

  it("finds an unchanged file by id", () => {
    const tree = buildTree(files, undefined, new Map([listed("", ["src/"]), listed("src", ["b.ts"])]));
    expect(findUnchanged(tree, "src/b.ts")?.name).toBe("b.ts");
    expect(findUnchanged(tree, "src/app.ts")).toBeUndefined();
  });
});

describe("visibleRows under All", () => {
  const files = [file("src/app.ts")];
  const listings = new Map([listed("", ["docs/", "src/"]), listed("docs", ["a.md"]), listed("src", ["b.ts"])]);
  const tree = buildTree(files, undefined, listings);
  const shown = (closed: Set<string>, opened: Set<string>) =>
    visibleRows(tree, closed, opened).map((row) => `${"  ".repeat(row.depth)}${row.key}${row.open === null ? "" : row.open ? " -" : " +"}`);

  it("opens the folders with changed files, and others only by hand", () => {
    expect(shown(new Set(), new Set())).toEqual(["d:docs +", "d:src -", "  f:src/app.ts", "  u:src/b.ts"]);
    const docs = tree[0] as FolderNode;
    const opened = toggleOpened(new Set(), docs, true);
    expect(shown(new Set(), opened)).toEqual(["d:docs -", "  u:docs/a.md", "d:src -", "  f:src/app.ts", "  u:src/b.ts"]);
    expect(toggleOpened(opened, docs, false)).toEqual(new Set());
    // Closing a folder with changed files: the usual `closed` set.
    expect(shown(toggleClosed(new Set(), tree[1] as FolderNode, false), new Set())).toEqual(["d:docs +", "d:src +"]);
  });

  it("lists the top and every open folder", () => {
    const rows = visibleRows(tree, new Set(), new Set(["docs"]));
    expect(foldersToList(rows)).toEqual(["", "docs", "src"]);
    expect(foldersToList(visibleRows(tree, new Set(["src"]), new Set()))).toEqual([""]);
  });

  it("never selects a note", () => {
    const loading = buildTree([], undefined, new Map<FolderId, FolderState>([["" as FolderId, { status: "loading" }]]));
    expect(visibleRows(loading, new Set(), new Set())).toMatchObject([{ key: "n:", disabled: true, open: null }]);
  });
});

describe("startListing and finishListing", () => {
  const one = "comparison-1" as ComparisonId;
  const two = "comparison-2" as ComparisonId;
  const id = (path: string) => path as FolderId;
  const listing = (folder: string, later = false): FolderListing => ({
    folder: id(folder),
    entries: [],
    cutShort: false,
    missing: false,
    later,
  });
  const none: Listed = { comparison: null, folders: new Map() };
  const statuses = (listed: Listed) =>
    [listed.comparison, ...[...listed.folders].map(([folder, state]) => `${folder}:${state.status}`)];

  it("marks the folders asked for as loading, then fills them in", () => {
    let listed = startListing(none, one, [id(""), id("src")]);
    expect(statuses(listed)).toEqual([one, ":loading", "src:loading"]);
    listed = finishListing(listed, one, { ids: [id(""), id("src")], listings: [listing(""), listing("src")] });
    expect(statuses(listed)).toEqual([one, ":ok", "src:ok"]);
    listed = startListing(listed, one, [id("docs")]);
    listed = finishListing(listed, one, { error: "boom", ids: [id("docs")] });
    expect(statuses(listed)).toEqual([one, ":ok", "src:ok", "docs:error"]);
  });

  it("starts from none for another comparison", () => {
    const listed = finishListing(startListing(none, one, [id("")]), one, { ids: [id("")], listings: [listing("")] });
    expect(statuses(startListing(listed, two, [id("")]))).toEqual([two, ":loading"]);
  });

  it("drops a late answer for an older comparison, whatever the order", () => {
    // Both asked for; the newer comparison's answer comes first, or last.
    let listed = startListing(startListing(none, one, [id("old")]), two, [id("")]);
    const newerFirst = finishListing(finishListing(listed, two, { ids: [id("")], listings: [listing("")] }), one, {
      ids: [id("old")],
      listings: [listing("old")],
    });
    expect(statuses(newerFirst)).toEqual([two, ":ok"]);
    listed = finishListing(listed, one, { error: "late", ids: [id("old")] });
    expect(statuses(listed)).toEqual([two, ":loading"]);
    expect(statuses(finishListing(listed, two, { ids: [id("")], listings: [listing("")] }))).toEqual([two, ":ok"]);
  });

  it("marks a folder the answer left out as failed, never loading", () => {
    let listed = startListing(none, one, [id(""), id("src")]);
    listed = finishListing(listed, one, { ids: [id(""), id("src")], listings: [listing("")] });
    expect(statuses(listed)).toEqual([one, ":ok", "src:error"]);
    expect(listingPending(listed.folders)).toBe(false);
  });

  it("says whether a call is still out", () => {
    let listed = startListing(none, one, [id("")]);
    expect(listingPending(listed.folders)).toBe(true);
    listed = finishListing(listed, one, { ids: [id("")], listings: [listing("")] });
    expect(listingPending(listed.folders)).toBe(false);
  });

  it("forgets a failed folder to retry it, and only a failed one", () => {
    let listed = startListing(none, one, [id(""), id("src")]);
    listed = finishListing(listed, one, { ids: [id("")], listings: [listing("")] });
    expect(retryListing(listed, id("src"))).toBe(listed);
    expect(retryListing(listed, id(""))).toBe(listed);
    listed = finishListing(listed, one, { error: "busy", ids: [id("src")] });
    expect(statuses(retryListing(listed, id("src")))).toEqual([one, ":ok"]);
  });

  it("forgets a folder to ask for later, so it is asked for again", () => {
    let listed = startListing(none, one, [id("big"), id("small")]);
    listed = finishListing(listed, one, {
      ids: [id("big"), id("small")],
      listings: [listing("big"), listing("small", true)],
    });
    expect(statuses(listed)).toEqual([one, "big:ok"]);
  });
});

describe("shownListings across a Refresh (T150)", () => {
  const one = "comparison-1" as ComparisonId;
  const two = "comparison-2" as ComparisonId;
  const id = (path: string) => path as FolderId;
  const listing = (folder: string): FolderListing => ({
    folder: id(folder),
    entries: [],
    cutShort: false,
    missing: false,
    later: false,
  });
  const none: Listed = { comparison: null, folders: new Map() };
  const shown = (listings: ReturnType<typeof shownListings>) =>
    [...listings].map(([folder, state]) => `${folder}:${state.status}`).sort();
  // Comparison one of sides "x", with the top and src listed.
  const listedOne = finishListing(startListing(none, one, [id(""), id("src")], "x"), one, {
    ids: [id(""), id("src")],
    listings: [listing(""), listing("src")],
  });

  it("shows the last listings for a new comparison of the same sides, before and while it lists", () => {
    expect(shown(shownListings(listedOne, two, "x"))).toEqual([":ok", "src:ok"]);
    const relisting = startListing(listedOne, two, [id(""), id("src")], "x");
    expect(shown(shownListings(relisting, two, "x"))).toEqual([":ok", "src:ok"]);
    // The requests follow only the new comparison's own state.
    expect([...relisting.folders.values()].map((state) => state.status)).toEqual(["loading", "loading"]);
  });

  it("replaces a kept listing once the folder is listed again, and shows a new failure", () => {
    let listed = startListing(listedOne, two, [id(""), id("src")], "x");
    // The answer covers both, but leaves src out: src failed this time.
    listed = finishListing(listed, two, { ids: [id(""), id("src")], listings: [listing("")] });
    expect(listed.folders.get(id(""))?.status).toBe("ok");
    expect(shown(shownListings(listed, two, "x"))).toEqual([":ok", "src:error"]);
  });

  it("starts from none for other sides", () => {
    expect(shown(shownListings(listedOne, two, "y"))).toEqual([]);
    expect(shownListings(startListing(listedOne, two, [id("")], "y"), two, "y").get(id("src"))).toBeUndefined();
  });

  it("keeps only listings that loaded", () => {
    const failed = finishListing(startListing(none, one, [id("docs")], "x"), one, { error: "boom", ids: [id("docs")] });
    expect(shown(shownListings(failed, two, "x"))).toEqual([]);
  });

  it("never brings an older listing back after a failed relist (retry, or another Refresh)", () => {
    let listed = startListing(listedOne, two, [id("src")], "x");
    listed = finishListing(listed, two, { error: "boom", ids: [id("src")] });
    expect(shownListings(listed, two, "x").get(id("src"))?.status).toBe("error");
    // Retry: the error is forgotten so the folder is asked for again; nothing old shows meanwhile.
    expect(shownListings(retryListing(listed, id("src")), two, "x").get(id("src"))).toBeUndefined();
    // Another Refresh: only the top's kept listing comes along.
    const three = "comparison-3" as ComparisonId;
    expect(shown(shownListings(listed, three, "x"))).toEqual([":ok"]);
  });

  it("keeps a kept listing for a folder the answer defers (`later`)", () => {
    let listed = startListing(listedOne, two, [id(""), id("src")], "x");
    listed = finishListing(listed, two, {
      ids: [id(""), id("src")],
      listings: [listing(""), { ...listing("src"), later: true }],
    });
    expect(shown(shownListings(listed, two, "x"))).toEqual([":ok", "src:ok"]);
    expect(listed.folders.has(id("src"))).toBe(false);
  });

  it("leaves out of a kept listing the files the new comparison lists as changed", () => {
    const withFiles = (folder: string, ...files: string[]): FolderListing => ({
      ...listing(folder),
      entries: files.map((path) => ({ kind: "file" as const, id: path as FileId, path })),
    });
    const one2 = finishListing(startListing(none, one, [id("docs")], "x"), one, {
      ids: [id("docs")],
      listings: [withFiles("docs", "docs/guide.md", "docs/intro.md", "docs/new.md")],
    });
    const changed = [file("docs/guide.md"), file("docs/new.md", "renamed", "docs/old.md")];
    const state = shownListings(one2, two, "x", changed).get(id("docs"));
    expect(state?.status === "ok" && state.listing.entries.map((e) => e.path)).toEqual(["docs/intro.md"]);
  });

  it("lists again every kept folder after a Refresh, outermost first, until each is answered", () => {
    // Comparison one: the top, docs and docs/api (a compact `docs/api` row: docs holds only api).
    const nested = finishListing(startListing(none, one, [id(""), id("docs"), id("docs/api")], "x"), one, {
      ids: [id(""), id("docs"), id("docs/api")],
      listings: [listing(""), listing("docs"), listing("docs/api")],
    });
    // The first render of comparison two, before its first call: the open row asks only for docs/api.
    const first = outermostFirst([...keptToRelist(nested, two, "x"), id("docs/api")]);
    expect(first).toEqual(["", "docs", "docs/api"]);
    let listed = startListing(nested, two, first, "x");
    expect(keptToRelist(listed, two, "x")).toEqual([]);
    // docs gained an unchanged file: it shows once docs is answered.
    const docs: FolderListing = { ...listing("docs"), entries: [{ kind: "file", id: "docs/new.md" as FileId, path: "docs/new.md" }] };
    listed = finishListing(listed, two, { ids: first, listings: [listing(""), docs, listing("docs/api")] });
    const state = shownListings(listed, two, "x").get(id("docs"));
    expect(state?.status === "ok" && state.listing.entries.map((entry) => entry.path)).toEqual(["docs/new.md"]);
    expect(keptToRelist(listed, two, "x")).toEqual([]);
    expect(listed.kept?.size).toBe(0);
    // Other sides: nothing to list again.
    expect(keptToRelist(nested, two, "y")).toEqual([]);
  });

  it("drops what is kept inside a folder B no longer has", () => {
    const nested = finishListing(startListing(none, one, [id("docs"), id("docs/api"), id("docsy")], "x"), one, {
      ids: [id("docs"), id("docs/api"), id("docsy")],
      listings: [listing("docs"), listing("docs/api"), listing("docsy")],
    });
    let listed = startListing(nested, two, [id("docs")], "x");
    listed = finishListing(listed, two, { ids: [id("docs")], listings: [{ ...listing("docs"), missing: true }] });
    expect([...(listed.kept?.keys() ?? [])]).toEqual(["docsy"]);
    expect(shownListings(listed, two, "x").has(id("docs/api"))).toBe(false);
  });

  it("keeps the kept listings through a second Refresh before they were listed again", () => {
    const relisting = startListing(listedOne, two, [id("")], "x");
    const three = "comparison-3" as ComparisonId;
    expect(shown(shownListings(relisting, three, "x"))).toEqual([":ok", "src:ok"]);
  });
});

describe("nextBatch", () => {
  const ids = (...list: string[]) => list as FolderId[];

  it("takes folders in order, at most the backend's number per call", () => {
    const many = Array.from({ length: MAX_FOLDERS_PER_CALL + 2 }, (_, i) => `f${i}` as FolderId);
    const { batch, tooLong } = nextBatch(many);
    expect(batch).toEqual(many.slice(0, MAX_FOLDERS_PER_CALL));
    expect(tooLong).toEqual([]);
  });

  it("stops before the ids pass the backend's bytes, counted in UTF-8", () => {
    const third = "a".repeat(MAX_ID_BYTES_PER_CALL / 3);
    expect(nextBatch(ids("", `x${third}`, `y${third}`, `z${third}`)).batch).toEqual(ids("", `x${third}`, `y${third}`));
    // "é" is two bytes: two of these pass the limit together.
    const accents = "é".repeat(MAX_ID_BYTES_PER_CALL / 4 + 1);
    expect(nextBatch(ids(`a${accents}`, `b${accents}`)).batch).toEqual(ids(`a${accents}`));
  });

  it("sets aside a folder whose id alone is too long, and lists the others", () => {
    const huge = "a".repeat(MAX_ID_BYTES_PER_CALL + 1);
    expect(nextBatch(ids("", huge, "src"))).toEqual({ batch: ids("", "src"), tooLong: ids(huge) });
    expect(ID_TOO_LONG).toContain("too long");
  });
});

describe("openedFor", () => {
  it("adds the folders of the file shown, so they stay open without changed files", () => {
    expect([...openedFor(new Set(["src"]), "docs/api/guide.md")]).toEqual(["src", "docs", "docs/api"]);
    const same = new Set(["docs"]);
    expect(openedFor(same, "docs/guide.md")).toBe(same);
    expect(openedFor(same, undefined)).toBe(same);
    expect(openedFor(same, "top.md")).toBe(same);
  });

  it("never opens a folder the user closed", () => {
    const tree = buildTree([], undefined, new Map([
      ["" as FolderId, { status: "ok", listing: { folder: "" as FolderId, entries: [{ kind: "folder", id: "docs" as FolderId, path: "docs" }], cutShort: false, missing: false, later: false } }],
      ["docs" as FolderId, { status: "ok", listing: { folder: "docs" as FolderId, entries: [{ kind: "file", id: "docs/guide.md" as FileId, path: "docs/guide.md" }], cutShort: false, missing: false, later: false } }],
    ]));
    const opened = openedFor(new Set(), "docs/guide.md");
    expect(visibleRows(tree, new Set(), opened).map((row) => row.key)).toContain("u:docs/guide.md");
    expect(visibleRows(tree, new Set(["docs"]), opened).map((row) => row.key)).not.toContain("u:docs/guide.md");
  });
});

describe("two folders with the same label (T184)", () => {
  // A folder named `a` and the byte FF, and one really named `a\xFF`: the label
  // is the same, the ids differ (an id writes a `\` as `\\`).
  const byteFolder = "a\\xFF";
  const slashFolder = "a\\\\xFF";
  const label = "a\\xFF";
  const x: ChangedFile = { kind: "modified", id: `${byteFolder}/x.ts` as FileId, path: `${label}/x.ts`, oldPath: null };
  const y: ChangedFile = { kind: "added", id: `${slashFolder}/y.ts` as FileId, path: `${label}/y.ts`, oldPath: null };

  it("shows two rows, each with its own file", () => {
    const tree = buildTree([x, y]);
    // Same label: a fixed order by key path (`a\\xFF` before `a\xFF`).
    expect(outline(tree)).toEqual([`${label}/ (1)`, "  y.ts", `${label}/ (1)`, "  x.ts"]);
    expect(new Set(tree.map((node) => node.key)).size).toBe(2);
  });

  it("closes and opens one without the other", () => {
    const tree = buildTree([x, y]);
    const [first, second] = tree as FolderNode[];
    const rows = visibleRows(tree, toggleClosed(new Set(), first, false)).map((row) => row.key);
    expect(rows).not.toContain(first.children[0].key);
    expect(rows).toContain(second.children[0].key);
    const both = visibleRows(tree, toggleClosed(new Set(), second, false)).map((row) => row.key);
    expect(both).toContain(first.children[0].key);
    expect(both).not.toContain(second.children[0].key);
  });

  it("keeps the label path of a row, compact chain included, for its tooltip", () => {
    const deep: ChangedFile = { kind: "added", id: `top/${slashFolder}/in/z.ts` as FileId, path: `top/${label}/in/z.ts`, oldPath: null };
    const [top] = buildTree([deep]) as FolderNode[];
    // `top/a\\xFF/in` is one compact row: its id path differs from what is shown.
    expect(top.name).toBe(`top/${label}/in`);
    expect(top.labelPath).toBe(`top/${label}/in`);
    expect(top.path).toBe(`top/${slashFolder}/in`);
    const nested = buildTree([x, file("src/lib/k.ts"), file("src/top.ts")]) as FolderNode[];
    const src = nested.find((node) => node.name === "src") as FolderNode;
    expect((src.children[0] as FolderNode).labelPath).toBe("src/lib");
  });

  it("lists each folder's own contents under All", () => {
    // The helper `listed` makes labels from ids, so the top folder's entries are made by hand.
    const folder = (id: string): FolderEntry => ({ kind: "folder", id: id as FolderId, path: label });
    const top: FolderState = {
      status: "ok",
      listing: { folder: "" as FolderId, entries: [folder(byteFolder), folder(slashFolder)], cutShort: false, missing: false, later: false },
    };
    const listings = new Map<FolderId, FolderState>([
      ["" as FolderId, top],
      listed(byteFolder, ["one.ts"]),
      listed(slashFolder, ["two.ts"]),
    ]);
    const tree = buildTree([], undefined, listings);
    expect(outline(tree)).toEqual([`${label}/ (0)`, "  = two.ts", `${label}/ (0)`, "  = one.ts"]);
    expect((tree as FolderNode[]).map((folder) => folder.id)).toEqual([slashFolder, byteFolder]);
  });

  it("keeps a changed file and a listed folder of one id together", () => {
    const listings = new Map<FolderId, FolderState>([
      listed("", [`${byteFolder}/`, `${slashFolder}/`]),
      listed(byteFolder, ["one.ts"]),
    ]);
    const tree = buildTree([x, y], undefined, listings);
    expect(outline(tree)).toEqual([`${label}/ (1)`, "  y.ts", `${label}/ (1)`, "  = one.ts", "  x.ts"]);
  });

  it("opens the folders of an unchanged file by id", () => {
    expect([...openedFor(new Set(), `${slashFolder}/two.ts`)]).toEqual([slashFolder]);
  });
});
