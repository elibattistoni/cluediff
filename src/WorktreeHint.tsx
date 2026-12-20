/**
 * The hint after an outside open of the main folder (CD-460): other worktrees
 * exist, and the agent may have worked in one of them. It only points to the
 * worktree picker; ignoring or closing it changes nothing.
 */
import type { Worktree } from "./backend";
import { CloseIcon, IconButton } from "./ui";

/** How many other worktrees to point to: only for an open that landed on the main one. */
export function otherWorktrees(list: readonly Worktree[]): number {
  const opened = list.find((w) => w.opened);
  return opened?.main ? list.filter((w) => !w.main).length : 0;
}

export function hintText(others: number): string {
  return `${others} other ${others === 1 ? "worktree" : "worktrees"}`;
}

export function WorktreeHint({
  others,
  shortcut,
  onReview,
  onDismiss,
}: {
  others: number;
  /** "⌘⇧O" or "Ctrl+Shift+O"; none where the key isn't handled (the demo). */
  shortcut?: string;
  onReview: () => void;
  onDismiss: () => void;
}) {
  return (
    <div className="worktree-hint" role="status">
      <span>
        {hintText(others)} ·{" "}
        <button type="button" className="link-button" onClick={onReview}>
          Review a worktree…
        </button>{" "}
        {shortcut && <span className="muted">({shortcut})</span>}
      </span>
      <IconButton icon={<CloseIcon />} label="Dismiss" onClick={onDismiss} />
    </div>
  );
}
