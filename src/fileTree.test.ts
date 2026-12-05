import { describe, expect, it } from "vitest";
import type { ChangeKind, ChangedFile, FileId } from "./backend";
import { type FolderNode, type TreeNode, buildTree, firstFile, toggleClosed, visibleRows } from "./fileTree";

function file(path: string, kind: ChangeKind = "modified", oldPath: string | null = null): ChangedFile {
  return { kind, id: (oldPath ? `${oldPath}\0${path}` : path) as FileId, path, oldPath };
}

/** The tree as text: folders end in `/`, children indented two spaces. */
function outline(nodes: readonly TreeNode[], indent = ""): string[] {
  return nodes.flatMap((node) =>
    node.type === "folder"
      ? [`${indent}${node.name}/ (${node.fileCount})`, ...outline(node.children, `${indent}  `)]
      : [`${indent}${node.file.path.split("/").pop()}`],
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
    const start = performance.now();
    const tree = buildTree(files);
    const rows = visibleRows(tree, new Set());
    const ms = performance.now() - start;
    console.log(`buildTree + visibleRows, 50,000 files: ${ms.toFixed(0)} ms`);
    expect(rows.length).toBe(50_000 + 1 + 50 + 50 * 7);
    // Generous, so a slow CI machine doesn't fail it; the log has the number.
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

describe("firstFile", () => {
  it("is the first file in the tree's order, even inside a closed folder", () => {
    const tree = buildTree([file("z.txt"), file("a/b.txt")]);
    expect(firstFile(tree)?.path).toBe("a/b.txt");
  });
});
