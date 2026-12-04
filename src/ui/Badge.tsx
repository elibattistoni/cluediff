import type { ChangeKind } from "../backend";
import { KIND_BADGE } from "../compare";

/** What each change kind is called, for screen readers and tooltips. */
export const KIND_NAME: Record<ChangeKind, string> = {
  added: "added",
  modified: "modified",
  deleted: "deleted",
  renamed: "renamed",
  copied: "copied",
  typeChanged: "type changed",
};

/** The colour token of each kind: M and T share one, R and C share one. */
export const KIND_COLOR: Record<ChangeKind, "added" | "deleted" | "modified" | "renamed"> = {
  added: "added",
  modified: "modified",
  deleted: "deleted",
  renamed: "renamed",
  copied: "renamed",
  typeChanged: "modified",
};

/** The "A" or "B" badge, in the side's own colour (orange A, sky-blue B, as in the app icon). */
export function SideBadge({ side }: { side: "A" | "B" }) {
  return <span className={`badge side-badge side-${side.toLowerCase()}`}>{side}</span>;
}

/**
 * The change kind of a file: its letter on a tint of its colour. The letter
 * keeps it readable without colour; screen readers hear the full word.
 */
export function KindBadge({ kind }: { kind: ChangeKind }) {
  return (
    <span className={`badge kind-badge kind-${KIND_COLOR[kind]}`} title={KIND_NAME[kind]}>
      <span aria-hidden="true">{KIND_BADGE[kind]}</span>
      <span className="visually-hidden">{KIND_NAME[kind]}</span>
    </span>
  );
}

/** A round pill with a number, e.g. the count of changed files. */
export function CountPill({ count, label }: { count: number; label?: string }) {
  return (
    <span className="count-pill" aria-label={label}>
      {count}
    </span>
  );
}

/** A short muted word next to a name, e.g. "opened" or "current". */
export function Tag({ children }: { children: string }) {
  return <span className="tag">{children}</span>;
}
