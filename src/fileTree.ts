/**
 * The Files tab's folder tree (T180): the changed files grouped by folder,
 * with the ignored names when they are shown, and the rows it shows with
 * some folders closed. Plain functions, tested without a DOM; `Tree`
 * (src/ui/Tree.tsx) draws the rows.
 */
import type { ChangedFile, ChangedFiles } from "./backend";

export type TreeNode = FolderNode | FileNode | IgnoredNode;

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
  /** How many changed files are below it, at any depth (ignored names don't count). */
  fileCount: number;
}

export interface FileNode {
  type: "file";
  /** Unique among the rows: `f:` and the file's id. */
  key: string;
  file: ChangedFile;
}

/**
 * An ignored file or folder of a worktree side: a name only, never opened.
 * An ignored folder is one row, never walked (the backend doesn't look
 * inside it).
 */
export interface IgnoredNode {
  type: "ignored";
  /** Unique among the rows: `i:` and the label (a folder's ends in `/`). */
  key: string;
  /** The last part of the path; a folder's ends in `/`. */
  name: string;
  /** The label as the backend gives it (a folder's ends in `/`). */
  path: string;
  folder: boolean;
  /** The worktree sides that ignore it. */
  sides: ("a" | "b")[];
}

/**
 * The tree of `files`, by their `path` (the path in B, in A for a deleted
 * file), with the `ignored` names of each side when given. Paths are git
 * paths, so only `/` separates folders; a `\` is part of a name. In each
 * folder, folders come first, then files, then ignored folders and files,
 * each by name (case and accents ignored, numbers in order: `file2` before
 * `file10`). A folder that holds only one folder shows as one row with it,
 * as VS Code's compact folders do (Elisa's choice). An ignored name shown
 * already, as a changed file or as a folder holding changed files (the
 * other side tracks it), isn't shown again. An ignored folder whose path
 * holds only ignored names of the other side keeps its own row.
 */
export function buildTree(
  files: readonly ChangedFile[],
  ignored?: ChangedFiles["ignored"],
): TreeNode[] {
  interface Draft {
    folders: Map<string, Draft>;
    files: ChangedFile[];
    /** Ignored entries, by name (a folder's with its final `/`). */
    ignored: Map<string, IgnoredNode>;
  }
  const draft = (): Draft => ({ folders: new Map(), files: [], ignored: new Map() });
  const root = draft();
  /** The folder draft for the folders of `parts`, made as needed. */
  const folderOf = (parts: readonly string[]): Draft => {
    let at = root;
    // An empty part (a path with `//`) can't come from git; it would only
    // make an unnamed folder, so it is skipped.
    for (const part of parts) {
      if (part === "") continue;
      let next = at.folders.get(part);
      if (!next) {
        next = draft();
        at.folders.set(part, next);
      }
      at = next;
    }
    return at;
  };
  for (const file of files) folderOf(file.path.split("/").slice(0, -1)).files.push(file);

  const changed = new Set(files.map((file) => file.path));
  for (const side of ["a", "b"] as const) {
    for (const label of ignored?.[side] ?? []) {
      const folder = label.endsWith("/");
      const path = folder ? label.slice(0, -1) : label;
      const parts = path.split("/");
      const last = parts[parts.length - 1];
      if (last === "" || (!folder && changed.has(path))) continue;
      const name = folder ? `${last}/` : last;
      const at = folderOf(parts.slice(0, -1));
      const found = at.ignored.get(name);
      if (found) {
        if (!found.sides.includes(side)) found.sides.push(side);
      } else {
        at.ignored.set(name, { type: "ignored", key: `i:${label}`, name, path: label, folder, sides: [side] });
      }
    }
  }

  const toNodes = (draft: Draft, dir: string): TreeNode[] => {
    const folders: FolderNode[] = [];
    for (const [name, child] of draft.folders) {
      let label = name;
      let path = dir ? `${dir}/${name}` : name;
      const paths = [path];
      let inner = child;
      // Merge a chain of folders that each hold only one folder.
      while (inner.files.length === 0 && inner.ignored.size === 0 && inner.folders.size === 1) {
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
        fileCount: children.reduce(
          (n, c) => n + (c.type === "file" ? 1 : c.type === "folder" ? c.fileCount : 0),
          0,
        ),
      });
    }
    folders.sort((x, y) => compareNames(x.name, y.name));
    const fileNodes: FileNode[] = draft.files
      .map((file): FileNode => ({ type: "file", key: `f:${file.id}`, file }))
      .sort((x, y) => compareNames(fileName(x.file), fileName(y.file)) || compareIds(x, y));
    // An ignored folder that also holds changed files has its folder row already.
    const shown = new Set(folders.filter((f) => f.fileCount > 0).map((f) => f.paths[0]));
    const ignoredNodes = [...draft.ignored.values()]
      .filter((node) => !(node.folder && shown.has(node.path.slice(0, -1))))
      .sort((x, y) => Number(y.folder) - Number(x.folder) || compareNames(x.name, y.name));
    return [...folders, ...fileNodes, ...ignoredNodes];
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
  /** For a folder: whether it is open. `null` for a file or an ignored name. */
  open: boolean | null;
  /** An ignored name: shown, never chosen. */
  disabled: boolean;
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
        disabled: node.type === "ignored",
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
    if (node.type !== "folder") continue;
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
