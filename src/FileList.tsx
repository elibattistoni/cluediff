import { type ReactNode, memo } from "react";
import type { ChangedFile, ChangedFiles, LineCounts } from "./backend";
import { ignoredCutShortNote, ignoredOnlyIn, ignoredTooltip, visibleText } from "./compare";
import type { FolderNode, TreeRow, UnchangedNode } from "./fileTree";
import { type CountsById, countsLabel } from "./lineCounts";
import { IgnoredBadge, KindBadge, SideBadge, Tree } from "./ui";
import type { AsyncState } from "./useAsync";

/** Memoized: its props stay the same while the panel is resized. */
export const FileList = memo(function FileList({
  state,
  rows,
  lineCounts,
  selectedKey,
  allFiles,
  hasSides,
  bothWorktrees,
  repoStatus,
  parentMissing,
  onSelect,
  onToggle,
}: {
  state: AsyncState<ChangedFiles>;
  /** The folder tree's shown rows (see `visibleRows`). */
  rows: TreeRow[];
  /** Added and removed lines of the changed files counted so far. */
  lineCounts: CountsById;
  /** The selected row's key: `f:` and a changed file's id, `u:` and an unchanged one's. */
  selectedKey: string | undefined;
  /** "All": the tree has B's unchanged files too. */
  allFiles: boolean;
  /** A and B are both chosen. */
  hasSides: boolean;
  /** A and B are both worktrees: an ignored name says which side ignores it. */
  bothWorktrees: boolean;
  /** Loading the branches and worktrees; an error is shown above. */
  repoStatus: AsyncState<unknown>["status"];
  /**
   * The comparison failed for a shallow commit of the History tab: its
   * parent may not be in the clone. Only likely, not known: git's error
   * still shows (Codex review of PR #50).
   */
  parentMissing: boolean;
  /** A changed or unchanged file is chosen, by id. */
  onSelect: (id: string) => void;
  /** A folder is opened or closed. */
  onToggle: (folder: FolderNode, open: boolean) => void;
}) {
  if (repoStatus === "loading") return <p className="muted pad">Loading branches and worktrees…</p>;
  if (repoStatus === "error") return null;
  if (!hasSides) return <p className="muted pad">Choose A and B.</p>;
  if (state.status === "loading" || state.status === "idle") {
    return <p className="muted pad">Comparing…</p>;
  }
  if (state.status === "error") {
    return (
      <>
        {parentMissing && (
          <p className="notice pad">
            This commit is where a shallow clone was cut: its parent may not be in the clone.
          </p>
        )}
        <p className="error">Couldn't compare: {state.error}</p>
      </>
    );
  }
  const nested = (
    <>
      <NotCompared
        paths={state.data.nested}
        what={
          <>
            folders holding a <code>.git</code>
          </>
        }
        suffix="/"
      />
      <NotCompared paths={state.data.linked} what="files with more than one name (hard links)" />
      <CutShort note={ignoredCutShortNote(state.data.ignored, state.data.ignoredCutShort)} />
    </>
  );
  const noDifferences = state.data.files.length === 0 && (
    <p className="muted pad">No differences.</p>
  );
  // Without changes, the tree still shows the ignored names, if any.
  if (rows.length === 0) {
    return (
      <>
        {nested}
        {noDifferences}
      </>
    );
  }
  return (
    <>
      {nested}
      {noDifferences}
      <Tree
        label={allFiles ? "Files" : "Changed files"}
        rows={rows}
        selectedKey={selectedKey}
        onSelect={(row) =>
          row.node.type === "file"
            ? onSelect(row.node.file.id)
            : row.node.type === "unchanged" && onSelect(row.node.id)
        }
        onToggle={(row, open) => row.node.type === "folder" && onToggle(row.node, open)}
        rowTitle={(row) =>
          row.node.type === "folder"
            ? visibleText(row.node.labelPath)
            : row.node.type === "ignored"
              ? `${visibleText(row.node.path)} (${ignoredLabel(row.node.sides, bothWorktrees)})`
              : row.node.type === "unchanged"
                ? `${visibleText(row.node.path)} (${unchangedLabel(row.node)})`
                : row.node.type === "note"
                  ? row.node.text
                  : visibleText(
                row.node.file.oldPath
                  ? `${row.node.file.oldPath} → ${row.node.file.path}`
                  : row.node.file.path,
              )
        }
        renderRow={(row) =>
          row.node.type === "folder" ? (
            <>
              <span className="file-name">{visibleText(row.node.name)}</span>
              {row.node.fileCount > 0 && (
                <span className="tree-count" aria-hidden="true">
                  {row.node.fileCount}
                </span>
              )}
            </>
          ) : row.node.type === "ignored" ? (
            <IgnoredRow sides={row.node.sides} name={row.node.name} bothWorktrees={bothWorktrees} />
          ) : row.node.type === "unchanged" ? (
            <>
              <span className="badge kind-badge unchanged-badge">
                <span className="visually-hidden">{unchangedLabel(row.node)}</span>
              </span>
              <span className="file-name unchanged-name">{visibleText(row.node.name)}</span>
            </>
          ) : row.node.type === "note" ? (
            <span className={row.node.error ? "tree-note error-text" : "tree-note"}>{row.node.text}</span>
          ) : (
            <>
              <KindBadge kind={row.node.file.kind} />
              <FileName file={row.node.file} />
              <LineCountsLabel counts={lineCounts.get(row.node.file.id)} />
            </>
          )
        }
      />
    </>
  );
});

/**
 * An ignored name in the tree: the dashed circle, the name in grey, and
 * the side that ignores it when only one of two worktrees does. Shown,
 * never opened: its content is never read.
 */
function IgnoredRow({
  name,
  sides,
  bothWorktrees,
}: {
  name: string;
  sides: ("a" | "b")[];
  bothWorktrees: boolean;
}) {
  const only = ignoredOnlyIn(sides, bothWorktrees);
  const tooltip = ignoredTooltip(sides, bothWorktrees);
  return (
    <>
      <IgnoredBadge label={ignoredLabel(sides, bothWorktrees)} title={tooltip} />
      <span className="file-name ignored-name" title={tooltip}>
        {visibleText(name)}
      </span>
      {only && (
        <span className="tree-side" aria-hidden="true">
          <SideBadge side={only} title={tooltip} />
        </span>
      )}
    </>
  );
}

/** What an unchanged row says to screen readers and in its tooltip. */
function unchangedLabel(node: UnchangedNode): string {
  return node.kind === "file" ? "unchanged" : `unchanged ${node.kind}`;
}

/** What an ignored row says to screen readers and in its tooltip. */
function ignoredLabel(sides: ("a" | "b")[], bothWorktrees: boolean): string {
  const only = ignoredOnlyIn(sides, bothWorktrees);
  return only ? `ignored in ${only} only` : "ignored";
}

/** The note that a side's ignored names were cut short at the size limit. */
function CutShort({ note }: { note: string | null }) {
  return note ? <p className="notice pad">{note}</p> : null;
}

/**
 * Paths left out of the comparison: untracked folders that hold a `.git`
 * (e.g. a nested repository), and files with more than one name (a hard
 * link can be a file outside the worktree). Said, never hidden silently.
 */
function NotCompared({
  paths,
  what,
  suffix = "",
}: {
  paths: ChangedFiles["nested"];
  what: ReactNode;
  suffix?: string;
}) {
  const sides = (["a", "b"] as const).filter((side) => paths[side].length > 0);
  if (sides.length === 0) return null;
  return (
    <p className="notice pad nested">
      Not compared, {what}:{" "}
      {sides.map((side, i) => (
        <span key={side}>
          {i > 0 && "; "}
          {side.toUpperCase()}: {paths[side].map((path) => `${visibleText(path)}${suffix}`).join(", ")}
        </span>
      ))}
      .
    </p>
  );
}

/** "+12 −3" at the row's end; nothing while not counted, and for a file with no counts. */
function LineCountsLabel({ counts }: { counts: LineCounts | null | undefined }) {
  if (!counts) return null;
  return (
    <span className="line-counts" title={countsLabel(counts)}>
      <span aria-hidden="true">
        <span className="line-added">+{counts.added}</span>{" "}
        <span className="line-removed">−{counts.removed}</span>
      </span>
      <span className="visually-hidden">{countsLabel(counts)}</span>
    </span>
  );
}

/**
 * The file's name (the tree shows its folder). A rename also shows the old
 * name in grey: only the name when it stayed in the same folder, else the
 * old path.
 */
function FileName({ file }: { file: ChangedFile }) {
  const { name, dir } = gitSplit(file.path);
  const old = file.oldPath ? gitSplit(file.oldPath) : null;
  const oldLabel = old && (old.dir === dir ? old.name : file.oldPath);
  return (
    <span className="file-name">
      {visibleText(name)}
      {oldLabel && <span className="muted"> ← {visibleText(oldLabel)}</span>}
    </span>
  );
}

/** A git path's folder and name: only `/` separates them (a `\` is part of a name). */
function gitSplit(path: string): { name: string; dir: string } {
  const cut = path.lastIndexOf("/");
  return cut < 0 ? { name: path, dir: "" } : { name: path.slice(cut + 1), dir: path.slice(0, cut) };
}
