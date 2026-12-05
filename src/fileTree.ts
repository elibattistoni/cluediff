/**
 * The Files tab's folder tree (T180): the changed files grouped by folder,
 * and the rows it shows with some folders closed. Plain functions, tested
 * without a DOM; `Tree` (src/ui/Tree.tsx) draws the rows.
 */
import type { ChangedFile } from "./backend";

export type TreeNode = FolderNode | FileNode;

export interface FolderNode {
  type: "folder";
  /** Unique among the rows: `d:` and the folder's path. */
  key: string;
  /**
   * What the row says: the folder's name, or a chain of folders that each
   * hold only the next one, joined by `/` (`src-tauri/src/git`).
   */
  name: string;
  /** The last folder's path (`src-tauri/src/git`). */
  path: string;
  /**
   * The path of every folder the row stands for, outermost first
   * (`src-tauri`, `src-tauri/src`, `src-tauri/src/git`): the row is closed
   * when any of them is (see `visibleRows`), so a folder closed before a
   * Refresh merged it with others stays closed.
   */
  paths: string[];
  children: TreeNode[];
  /** How many files are below it, at any depth. */
  fileCount: number;
}

export interface FileNode {
  type: "file";
  /** Unique among the rows: `f:` and the file's id. */
  key: string;
  file: ChangedFile;
}

/**
 * The tree of `files`, by their `path` (the path in B, in A for a deleted
 * file). Paths are git paths, so only `/` separates folders; a `\` is part of
 * a name. In each folder, folders come first, then files, by name (case and
 * accents ignored, numbers in order: `file2` before `file10`). A folder that
 * holds only one folder shows as one row with it, as VS Code's compact
 * folders do (Elisa's choice).
 */
export function buildTree(files: readonly ChangedFile[]): TreeNode[] {
  interface Draft {
    folders: Map<string, Draft>;
    files: ChangedFile[];
  }
  const root: Draft = { folders: new Map(), files: [] };
  for (const file of files) {
    const parts = file.path.split("/");
    let at = root;
    // An empty part (a path with `//` or a final `/`) can't come from git;
    // it would only make an unnamed folder, so it is skipped.
    for (const part of parts.slice(0, -1)) {
      if (part === "") continue;
      let next = at.folders.get(part);
      if (!next) {
        next = { folders: new Map(), files: [] };
        at.folders.set(part, next);
      }
      at = next;
    }
    at.files.push(file);
  }

  const toNodes = (draft: Draft, dir: string): TreeNode[] => {
    const folders: FolderNode[] = [];
    for (const [name, child] of draft.folders) {
      let label = name;
      let path = dir ? `${dir}/${name}` : name;
      const paths = [path];
      let inner = child;
      // Merge a chain of folders that each hold only one folder.
      while (inner.files.length === 0 && inner.folders.size === 1) {
        const [nextName, next] = inner.folders.entries().next().value as [string, Draft];
        label = `${label}/${nextName}`;
        path = `${path}/${nextName}`;
        paths.push(path);
        inner = next;
      }
      const children = toNodes(inner, path);
      folders.push({
        type: "folder",
        key: `d:${path}`,
        name: label,
        path,
        paths,
        children,
        fileCount: children.reduce((n, c) => n + (c.type === "file" ? 1 : c.fileCount), 0),
      });
    }
    folders.sort((x, y) => compareNames(x.name, y.name));
    const fileNodes: FileNode[] = draft.files
      .map((file): FileNode => ({ type: "file", key: `f:${file.id}`, file }))
      .sort((x, y) => compareNames(fileName(x.file), fileName(y.file)) || compareIds(x, y));
    return [...folders, ...fileNodes];
  };
  return toNodes(root, "");
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** By name as a person reads it; names that only differ in case keep a fixed order. */
function compareNames(x: string, y: string): number {
  return collator.compare(x, y) || (x < y ? -1 : x > y ? 1 : 0);
}

/** Two files with the same label (see `ChangedFile.path`): a fixed order by id. */
function compareIds(x: FileNode, y: FileNode): number {
  return x.file.id < y.file.id ? -1 : x.file.id > y.file.id ? 1 : 0;
}

/** The last part of a git path. */
export function fileName(file: ChangedFile): string {
  const cut = file.path.lastIndexOf("/");
  return cut < 0 ? file.path : file.path.slice(cut + 1);
}

/** One line of the tree as shown: a folder or a file, at its depth. */
export interface TreeRow {
  key: string;
  node: TreeNode;
  /** 0 at the top. */
  depth: number;
  /** The folder row it is in; `null` at the top. */
  parent: string | null;
  /** Its place among the rows of its folder (1-based) and how many there are. */
  position: number;
  siblings: number;
  /** For a folder: whether it is open. `null` for a file. */
  open: boolean | null;
}

/**
 * The rows shown when the folders whose paths are in `closed` are closed:
 * every other folder is open, so a new folder (after a Refresh) shows its
 * files. A merged row is closed when any folder it stands for is.
 */
export function visibleRows(tree: readonly TreeNode[], closed: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (nodes: readonly TreeNode[], depth: number, parent: string | null) => {
    nodes.forEach((node, i) => {
      const open = node.type === "folder" ? !node.paths.some((path) => closed.has(path)) : null;
      rows.push({
        key: node.key,
        node,
        depth,
        parent,
        position: i + 1,
        siblings: nodes.length,
        open,
      });
      if (node.type === "folder" && open) walk(node.children, depth + 1, node.key);
    });
  };
  walk(tree, 0, null);
  return rows;
}

/** The first file in the tree's order, closed folders included; the default selection. */
export function firstFile(tree: readonly TreeNode[]): ChangedFile | undefined {
  for (const node of tree) {
    if (node.type === "file") return node.file;
    const inner = firstFile(node.children);
    if (inner) return inner;
  }
  return undefined;
}

/**
 * `closed` after opening or closing `folder`. Closing remembers its last
 * path: if a Refresh later splits the row, the folder whose files were
 * hidden stays closed. Opening forgets every path the row stands for, or a
 * path closed before a merge would keep it closed.
 */
export function toggleClosed(
  closed: ReadonlySet<string>,
  folder: FolderNode,
  open: boolean,
): Set<string> {
  const after = new Set(closed);
  if (open) for (const path of folder.paths) after.delete(path);
  else after.add(folder.path);
  return after;
}
