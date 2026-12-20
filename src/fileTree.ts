/**
 * The Files tab's folder tree (T180): the changed files grouped by folder,
 * with the ignored names when they are shown, and the rows it shows with
 * some folders closed. Plain functions, tested without a DOM; `Tree`
 * (src/ui/Tree.tsx) draws the rows.
 */
import type {
  ChangedFile,
  ChangedFiles,
  ComparisonId,
  FileId,
  FolderEntry,
  FolderId,
  FolderListing,
} from "./backend";

export type TreeNode = FolderNode | FileNode | UnchangedNode | IgnoredNode | NoteNode;

export interface FolderNode {
  type: "folder";
  /** Unique among the rows: `d:` and the folder's key path (see `path`). */
  key: string;
  /**
   * What the row says: the folder's name, or a chain of folders that each
   * hold only the next one, joined by `/` (`src-tauri/src/git`).
   */
  name: string;
  /**
   * The last folder's key path (`src-tauri/src/git`): its parts are the
   * folders' ids (names written as `FolderId` does), so two folders whose
   * labels look the same (see `ChangedFile.path`) have different ones. A
   * folder known only by an ignored name has its label there. The row's
   * `name` is the label.
   */
  path: string;
  /**
   * The key path of every folder the row stands for, outermost first
   * (`src-tauri`, `src-tauri/src`, `src-tauri/src/git`): the row is closed
   * when any of them is (see `visibleRows`), so a folder closed before a
   * Refresh merged it with others stays closed.
   */
  paths: string[];
  /** The last folder's path as shown (labels, `src-tauri/src/git`), for a tooltip: `path` is for identity. */
  labelPath: string;
  children: TreeNode[];
  /** How many changed files are below it, at any depth (ignored names don't count). */
  fileCount: number;
  /**
   * The last folder's id in B, to list it under "All"; `null` when it isn't
   * known (a folder made only of ignored names).
   */
  id: FolderId | null;
}

export interface FileNode {
  type: "file";
  /** Unique among the rows: `f:` and the file's id. */
  key: string;
  file: ChangedFile;
}

/**
 * A file of B the comparison didn't list as changed (under "All"): opened
 * read-only, from the comparison's own snapshot.
 */
export interface UnchangedNode {
  type: "unchanged";
  /** Unique among the rows: `u:` and the file's id. */
  key: string;
  id: FileId;
  /** The last part of the path. */
  name: string;
  /** The label as the backend gives it. */
  path: string;
  kind: Exclude<FolderEntry["kind"], "folder">;
}

/**
 * A line that says something about a folder's listing under "All": still
 * loading, cut short, or failed. Shown, never chosen.
 */
export interface NoteNode {
  type: "note";
  /** Unique among the rows: `n:` and the folder's path. */
  key: string;
  text: string;
  error: boolean;
}

/** What the tree knows of one of B's folders under "All". */
export type FolderState =
  | { status: "loading" }
  | { status: "ok"; listing: FolderListing }
  | { status: "error"; error: string };

/** The folders of B asked for under "All", by id. */
export type Listings = ReadonlyMap<FolderId, FolderState>;

/** B's folders asked for under "All", for one comparison. */
export interface Listed {
  comparison: ComparisonId | null;
  /** What was compared (the sides, the Ignored toggle): a Refresh compares the same again. */
  sides?: string;
  folders: Listings;
  /**
   * After a Refresh (same `sides`, new comparison), the last comparison's
   * listings: shown until the folder is listed again (T150), so the tree and
   * an open unchanged file don't flicker away meanwhile.
   */
  kept?: Listings;
}

/** The listings `listed` can show for a later comparison of the same `sides`: its own, over the ones it kept. */
function lastListings(listed: Listed): Listings {
  const shown = new Map(listed.kept ?? []);
  for (const [id, state] of listed.folders) {
    if (state.status === "ok" || !shown.has(id)) shown.set(id, state);
  }
  for (const [id, state] of shown) if (state.status !== "ok") shown.delete(id);
  return shown;
}

/**
 * `listed` with the folders `ids` loading for `comparison` of `sides`:
 * another comparison starts from none, keeping the last one's listings to
 * show meanwhile when it compares the same `sides` (a Refresh).
 */
export function startListing(
  listed: Listed,
  comparison: ComparisonId,
  ids: readonly FolderId[],
  sides?: string,
): Listed {
  const same = listed.comparison === comparison;
  const folders = new Map(same ? listed.folders : []);
  for (const id of ids) folders.set(id, { status: "loading" });
  const kept = same ? listed.kept : listed.comparison !== null && listed.sides === sides ? lastListings(listed) : undefined;
  return { comparison, sides: same ? listed.sides : sides, folders, kept };
}

/**
 * The listings to show for `comparison` of `sides`: its own, and while a
 * folder is listed again after a Refresh, the last comparison's (only
 * listings that loaded: a folder still loading or failed shows its own state).
 * Also before the first call for a new comparison goes out. A kept listing
 * leaves out the files `changed` now lists (B's side of a rename or copy):
 * they show once, as changed.
 */
export function shownListings(
  listed: Listed,
  comparison: ComparisonId,
  sides?: string,
  changed: readonly ChangedFile[] = [],
): Listings {
  const kept =
    listed.comparison === comparison
      ? listed.kept
      : listed.comparison !== null && listed.sides === sides
        ? lastListings(listed)
        : undefined;
  const own: Listings = listed.comparison === comparison ? listed.folders : new Map();
  if (!kept || kept.size === 0) return own;
  const now = new Set(changed.map((file) => bSideId(file)));
  const shown = new Map(own);
  for (const [id, state] of kept) {
    const mine = shown.get(id);
    if (mine !== undefined && mine.status !== "loading") continue;
    shown.set(id, withoutChanged(state, now));
  }
  return shown;
}

/** A changed file's id on B: the part after the NUL for a rename or copy. */
function bSideId(file: ChangedFile): string {
  const nul = file.id.indexOf("\u0000");
  return nul >= 0 ? file.id.slice(nul + 1) : file.id;
}

/** `state` without the entries whose file is in `changed`. */
function withoutChanged(state: FolderState, changed: ReadonlySet<string>): FolderState {
  if (state.status !== "ok" || changed.size === 0) return state;
  const entries = state.listing.entries.filter((entry) => entry.kind === "folder" || !changed.has(entry.id));
  return entries.length === state.listing.entries.length ? state : { status: "ok", listing: { ...state.listing, entries } };
}

/**
 * The folders a Refresh lists again before showing them as current: every
 * folder kept from the last comparison (`comparison` of `sides`) that this
 * one hasn't asked for yet, open or closed, outermost first. So a compact
 * row's outer folders (which decide its shape) and a closed folder holding
 * the selection are checked too, and the top folder comes first.
 */
export function keptToRelist(listed: Listed, comparison: ComparisonId, sides?: string): FolderId[] {
  const same = listed.comparison === comparison;
  const kept = same ? listed.kept : listed.comparison !== null && listed.sides === sides ? lastListings(listed) : undefined;
  if (!kept) return [];
  const own: Listings = same ? listed.folders : new Map();
  return outermostFirst([...kept.keys()].filter((id) => !own.has(id)));
}

/** `ids` without repeats, outermost first (the top folder, then by depth), else in order. */
export function outermostFirst(ids: readonly FolderId[]): FolderId[] {
  const depth = (id: FolderId) => (id === "" ? 0 : id.split("/").length);
  return [...new Set(ids)].sort((a, b) => depth(a) - depth(b));
}

/**
 * `opened` with the folders of the file `fileId` (a folder's key path is its
 * id, see `FolderNode.path`): a folder that
 * opened only because it held changed files stays open for the file shown
 * from it after those changes are gone. A folder the user closed stays closed
 * (see `visibleRows`).
 */
export function openedFor(opened: ReadonlySet<string>, fileId: string | undefined): ReadonlySet<string> {
  if (fileId === undefined) return opened;
  const folders = folderIdsOfId(fileId);
  if (folders.every((folder) => opened.has(folder))) return opened;
  return new Set([...opened, ...folders]);
}

/**
 * Whether a call for these folders is still out. The page makes one at a
 * time per comparison, so open folders never fill the backend's workers:
 * the next call goes when the answer comes.
 */
export function listingPending(listings: Listings): boolean {
  for (const state of listings.values()) if (state.status === "loading") return true;
  return false;
}

/** `listed` without folder `id`'s failed listing, so it is asked for again (e.g. when the folder is opened again). */
export function retryListing(listed: Listed, id: FolderId): Listed {
  if (listed.folders.get(id)?.status !== "error") return listed;
  const folders = new Map(listed.folders);
  folders.delete(id);
  return { ...listed, folders };
}

/** Most folders one call of `folderEntries` may ask for (the backend's limit). */
export const MAX_FOLDERS_PER_CALL = 500;
/** Most bytes of folder ids one call may ask with, in UTF-8 (the backend's limit). */
export const MAX_ID_BYTES_PER_CALL = 1024 * 1024;
/** The error of a folder whose id alone passes `MAX_ID_BYTES_PER_CALL`: never asked for. */
export const ID_TOO_LONG = "This folder's path is too long to list.";

/**
 * The folders of the next call of `folderEntries`, in order, within the
 * backend's limits on folders and id bytes, so a call is never refused as a
 * whole; and the folders whose id alone is too long, never asked for.
 */
export function nextBatch(ids: readonly FolderId[]): { batch: FolderId[]; tooLong: FolderId[] } {
  const encoder = new TextEncoder();
  const batch: FolderId[] = [];
  const tooLong: FolderId[] = [];
  let bytes = 0;
  let full = false;
  for (const id of ids) {
    const size = encoder.encode(id).length;
    if (size > MAX_ID_BYTES_PER_CALL) tooLong.push(id);
    else if (full || batch.length === MAX_FOLDERS_PER_CALL || bytes + size > MAX_ID_BYTES_PER_CALL) full = true;
    else {
      batch.push(id);
      bytes += size;
    }
  }
  return { batch, tooLong };
}

/** What a call of `folderEntries` for the folders `ids` answered: their listings, or an error for all of them. */
export type ListingAnswer = { ids: readonly FolderId[] } & ({ listings: readonly FolderListing[] } | { error: string });

/** The error of a folder an answer left out: it never stays loading, which would hold up every later call. */
export const NOT_ANSWERED = "The folder's listing didn't come back.";

/**
 * `listed` with the answer for `comparison`'s folders. Dropped when another
 * comparison is listed meanwhile, so a late answer never replaces the
 * current one. A folder to ask for `later` (the call's limits ran out
 * before it) is forgotten, so it is asked for again.
 */
export function finishListing(listed: Listed, comparison: ComparisonId, answer: ListingAnswer): Listed {
  if (listed.comparison !== comparison) return listed;
  const folders = new Map(listed.folders);
  if ("error" in answer) {
    for (const id of answer.ids) folders.set(id, { status: "error", error: answer.error });
  } else {
    for (const id of answer.ids) folders.set(id, { status: "error", error: NOT_ANSWERED });
    for (const listing of answer.listings) {
      if (listing.later) folders.delete(listing.folder);
      else folders.set(listing.folder, { status: "ok", listing });
    }
  }
  // A folder listed again for this comparison, even if it failed, no longer
  // shows the last one's listing (nor brings it back on a retry or the next
  // Refresh); one asked for `later` keeps it until then.
  let kept = listed.kept;
  if (kept) {
    const left = new Map(kept);
    for (const id of answer.ids) if (folders.has(id)) left.delete(id);
    // A folder B no longer has: nothing kept inside it shows either.
    if (!("error" in answer)) {
      for (const listing of answer.listings) {
        if (!listing.missing) continue;
        const inside = listing.folder === "" ? "" : `${listing.folder}/`;
        for (const id of [...left.keys()]) if (id !== listing.folder && id.startsWith(inside)) left.delete(id);
      }
    }
    kept = left;
  }
  return { ...listed, folders, kept };
}

/** The notes a folder's listing adds at its end. */
export const LOADING_NOTE = "Loading…";
export const CUT_SHORT_NOTE = "Some entries aren't shown: this folder has too many to list.";

/**
 * The ids of the folders a changed file is in, outermost first (see
 * `FolderId`): its id cut at each `/`, from the path after the NUL for a
 * rename or copy. A deleted file's folders may be gone from B.
 */
export function folderIdsOf(file: ChangedFile): FolderId[] {
  return folderIdsOfId(file.id);
}

/** `folderIdsOf` for a file's id. */
function folderIdsOfId(fileId: string): FolderId[] {
  const nul = fileId.indexOf("\u0000");
  const parts = (nul >= 0 ? fileId.slice(nul + 1) : fileId).split("/");
  return parts.slice(0, -1).map((_, i) => parts.slice(0, i + 1).join("/") as FolderId);
}

/** The last part of a folder's id: the folder's name as `FolderId` writes it. */
function lastPart(id: string): string {
  return id.slice(id.lastIndexOf("/") + 1);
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
 * file), with the `ignored` names of each side when given, and under "All"
 * B's folders listed so far (`listings`): their folders, their unchanged
 * files among the changed ones by name, and a note at a folder's end while
 * it loads, when it was cut short or failed. Paths are git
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
  listings?: Listings,
): TreeNode[] {
  interface Draft {
    folders: Map<string, Draft>;
    files: ChangedFile[];
    unchanged: UnchangedNode[];
    /** Ignored entries, by name (a folder's with its final `/`). */
    ignored: Map<string, IgnoredNode>;
    /** Its id in B, when known. */
    id: FolderId | null;
    /** B has it: a listing named it. */
    inB: boolean;
    /** Its whole listing is here: under "All", only then may it share a row with its one folder. */
    complete: boolean;
    note: NoteNode | null;
    /** Its key path (see `FolderNode.path`), `""` at the top. */
    path: string;
    /** Its name as shown (the label). */
    label: string;
  }
  const draft = (path: string, label: string): Draft => ({
    folders: new Map(),
    files: [],
    unchanged: [],
    ignored: new Map(),
    id: null,
    inB: false,
    complete: false,
    note: null,
    path,
    label,
  });
  const root = draft("", "");
  root.id = "" as FolderId;
  const byId = new Map<FolderId, Draft>([[root.id, root]]);
  /**
   * The folder draft for the folders of `parts` (labels), made as needed.
   * `ids`, when given, are their ids, part by part: a folder is told apart
   * by its id, so two with the same label stay two; `keepIds` also keeps
   * each id on its draft (under "All"). Without ids (ignored names), a
   * folder is told apart by its label.
   */
  const folderOf = (parts: readonly string[], ids?: readonly FolderId[], keepIds = false): Draft => {
    let at = root;
    // An empty part (a path with `//`) can't come from git; it would only
    // make an unnamed folder, so it is skipped.
    parts.forEach((part, i) => {
      if (part === "") return;
      const id = ids?.length === parts.length ? ids[i] : undefined;
      const seg = id === undefined ? part : lastPart(id);
      let next = at.folders.get(seg);
      if (!next) {
        next = draft(at.path ? `${at.path}/${seg}` : seg, part);
        at.folders.set(seg, next);
      }
      if (keepIds && id !== undefined && next.id === null) {
        next.id = id;
        byId.set(id, next);
      }
      at = next;
    });
    return at;
  };
  for (const file of files) {
    folderOf(file.path.split("/").slice(0, -1), folderIdsOf(file), listings !== undefined).files.push(file);
  }

  // B's listed folders, outer ones first: a folder's draft (and id) comes
  // from its parent's listing, or from a changed file below it.
  const depth = (id: string) => (id === "" ? 0 : id.split("/").length);
  const listed = [...(listings ?? [])].sort(([x], [y]) => depth(x) - depth(y));
  for (const [id, state] of listed) {
    const at = byId.get(id);
    if (!at) continue; // Not reached yet: its parent isn't listed.
    const noteKey = `n:${at.path}`;
    if (state.status === "loading") {
      at.note = { type: "note", key: noteKey, text: LOADING_NOTE, error: false };
      continue;
    }
    if (state.status === "error") {
      at.note = { type: "note", key: noteKey, text: `Couldn't list this folder: ${state.error}`, error: true };
      continue;
    }
    const { listing } = state;
    if (listing.missing) continue;
    at.complete = !listing.cutShort;
    if (listing.cutShort) at.note = { type: "note", key: noteKey, text: CUT_SHORT_NOTE, error: false };
    for (const entry of listing.entries) {
      const parts = entry.path.split("/");
      const name = parts[parts.length - 1];
      if (name === "") continue;
      if (entry.kind === "folder") {
        const seg = lastPart(entry.id);
        let child = at.folders.get(seg);
        if (!child) {
          child = draft(at.path ? `${at.path}/${seg}` : seg, name);
          at.folders.set(seg, child);
        }
        child.inB = true;
        if (child.id === null) {
          child.id = entry.id;
          byId.set(entry.id, child);
        }
      } else {
        at.unchanged.push({ type: "unchanged", key: `u:${entry.id}`, id: entry.id, name, path: entry.path, kind: entry.kind });
      }
    }
  }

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

  const toNodes = (draft: Draft, dir: string, dirLabel: string): TreeNode[] => {
    const folders: FolderNode[] = [];
    /** Folders B has (first path of the row), by a listing. */
    const inB = new Set<string>();
    for (const [seg, child] of draft.folders) {
      let label = child.label;
      let path = dir ? `${dir}/${seg}` : seg;
      const paths = [path];
      let inner = child;
      // Merge a chain of folders that each hold only one folder (under
      // "All", only once the folder's whole listing says so).
      while (
        inner.files.length === 0 &&
        inner.unchanged.length === 0 &&
        inner.ignored.size === 0 &&
        inner.note === null &&
        inner.folders.size === 1 &&
        (!listings || inner.complete)
      ) {
        const [nextSeg, next] = inner.folders.entries().next().value as [string, Draft];
        label = `${label}/${next.label}`;
        path = `${path}/${nextSeg}`;
        paths.push(path);
        inner = next;
      }
      const labelPath = dirLabel ? `${dirLabel}/${label}` : label;
      const children = toNodes(inner, path, labelPath);
      folders.push({
        type: "folder",
        key: `d:${path}`,
        name: label,
        path,
        paths,
        labelPath,
        children,
        fileCount: children.reduce(
          (n, c) => n + (c.type === "file" ? 1 : c.type === "folder" ? c.fileCount : 0),
          0,
        ),
        id: inner.id,
      });
      if (child.inB) inB.add(paths[0]);
    }
    // Two folders with the same label: a fixed order by key path.
    folders.sort((x, y) => compareNames(x.name, y.name) || (x.path < y.path ? -1 : x.path > y.path ? 1 : 0));
    // Changed and unchanged files together, by name.
    const fileNodes: (FileNode | UnchangedNode)[] = [
      ...draft.files.map((file): FileNode => ({ type: "file", key: `f:${file.id}`, file })),
      ...draft.unchanged,
    ].sort((x, y) => compareNames(leafName(x), leafName(y)) || compareKeys(x, y));
    // An ignored folder that also holds changed files, or that B has, has its folder row already.
    const shown = new Set(
      folders.filter((f) => f.fileCount > 0 || inB.has(f.paths[0])).map((f) => f.paths[0]),
    );
    const ignoredNodes = [...draft.ignored.values()]
      .filter((node) => !(node.folder && shown.has(dir ? `${dir}/${node.name.slice(0, -1)}` : node.name.slice(0, -1))))
      .sort((x, y) => Number(y.folder) - Number(x.folder) || compareNames(x.name, y.name));
    return [...folders, ...fileNodes, ...ignoredNodes, ...(draft.note ? [draft.note] : [])];
  };
  return toNodes(root, "", "");
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** By name as a person reads it; names that only differ in case keep a fixed order. */
function compareNames(x: string, y: string): number {
  return collator.compare(x, y) || (x < y ? -1 : x > y ? 1 : 0);
}

/** Two files with the same label (see `ChangedFile.path`): a fixed order by key (so by id). */
function compareKeys(x: FileNode | UnchangedNode, y: FileNode | UnchangedNode): number {
  return x.key < y.key ? -1 : x.key > y.key ? 1 : 0;
}

function leafName(node: FileNode | UnchangedNode): string {
  return node.type === "file" ? fileName(node.file) : node.name;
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
  /** For a folder: whether it is open. `null` for a file, an ignored name or a note. */
  open: boolean | null;
  /** An ignored name or a note: shown, never chosen. */
  disabled: boolean;
  /** For a folder: the key of each folder it stands for (see `focusHeir`). */
  aliases?: string[];
}

/**
 * The rows shown when the folders whose paths are in `closed` are closed:
 * every other folder is open, so a new folder (after a Refresh) shows its
 * files. A merged row is closed when any folder it stands for is. Under
 * "All" (`opened` given), a folder without changed files is open only when
 * the user opened it (one of its paths is in `opened`): the whole repository
 * would be too long a list.
 */
export function visibleRows(
  tree: readonly TreeNode[],
  closed: ReadonlySet<string>,
  opened?: ReadonlySet<string>,
): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (nodes: readonly TreeNode[], depth: number, parent: string | null) => {
    nodes.forEach((node, i) => {
      const open =
        node.type === "folder"
          ? !node.paths.some((path) => closed.has(path)) &&
            (opened === undefined || node.fileCount > 0 || node.paths.some((path) => opened.has(path)))
          : null;
      rows.push({
        key: node.key,
        node,
        depth,
        parent,
        position: i + 1,
        siblings: nodes.length,
        open,
        disabled: node.type === "ignored" || node.type === "note",
        ...(node.type === "folder" && { aliases: node.paths.map((path) => `d:${path}`) }),
      });
      if (node.type === "folder" && open) walk(node.children, depth + 1, node.key);
    });
  };
  walk(tree, 0, null);
  return rows;
}

/** Every changed file in the tree's order (folders first), closed folders included. */
export function filesInOrder(tree: readonly TreeNode[]): ChangedFile[] {
  return tree.flatMap((node) =>
    node.type === "file" ? [node.file] : node.type === "folder" ? filesInOrder(node.children) : [],
  );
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

/**
 * `opened` (the folders opened by hand under "All", see `visibleRows`)
 * after opening or closing `folder`: every path the row stands for.
 */
export function toggleOpened(
  opened: ReadonlySet<string>,
  folder: FolderNode,
  open: boolean,
): Set<string> {
  const after = new Set(opened);
  for (const path of folder.paths) {
    if (open) after.add(path);
    else after.delete(path);
  }
  return after;
}

/**
 * The folders of B to list under "All", for the rows shown: the top and
 * every open folder row whose id is known, in the order shown.
 */
export function foldersToList(rows: readonly TreeRow[]): FolderId[] {
  const ids: FolderId[] = ["" as FolderId];
  for (const row of rows) {
    if (row.node.type === "folder" && row.open && row.node.id !== null) ids.push(row.node.id);
  }
  return ids;
}

/** The unchanged file with this id in the tree, if it is there. */
export function findUnchanged(tree: readonly TreeNode[], id: string): UnchangedNode | undefined {
  for (const node of tree) {
    if (node.type === "unchanged" && node.id === id) return node;
    if (node.type !== "folder") continue;
    const inner = findUnchanged(node.children, id);
    if (inner) return inner;
  }
  return undefined;
}
