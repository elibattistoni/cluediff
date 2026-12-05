import type { ReactElement } from "react";
import type { ChangeKind } from "../backend";
import { ArrowIcon, CopyIcon, DashedCircleIcon, DotIcon, MinusIcon, PlusIcon, SwapIcon } from "./icons";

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
export function SideBadge({ side, title }: { side: "A" | "B"; title?: string }) {
  return (
    <span className={`badge side-badge side-${side.toLowerCase()}`} title={title}>
      {side}
    </span>
  );
}

/**
 * The symbol of each kind. Symbols, not letters: "A" already means side A
 * (T137). Kinds that share a colour have different shapes.
 */
export const KIND_SYMBOL: Record<ChangeKind, (props: { size?: number }) => ReactElement> = {
  added: PlusIcon,
  deleted: MinusIcon,
  modified: DotIcon,
  typeChanged: SwapIcon,
  renamed: ArrowIcon,
  copied: CopyIcon,
};

/** Size of the symbol inside the 20 × 18 px badge. */
export const KIND_SYMBOL_SIZE = 12;

/**
 * The change kind of a file: its symbol on a tint of its colour. The shape
 * keeps it readable without colour; screen readers hear the full word.
 */
export function KindBadge({ kind }: { kind: ChangeKind }) {
  const Shape = KIND_SYMBOL[kind];
  return (
    <span className={`badge kind-badge kind-${KIND_COLOR[kind]}`} title={KIND_NAME[kind]}>
      <Shape size={KIND_SYMBOL_SIZE} />
      <span className="visually-hidden">{KIND_NAME[kind]}</span>
    </span>
  );
}

/**
 * An ignored name in the Files tab, in the kind badge's place: a dashed
 * circle in `muted`, never a change colour. `label` is what screen readers
 * hear and the tooltip says (e.g. "ignored in B").
 */
export function IgnoredBadge({ label, title = label }: { label: string; title?: string }) {
  return (
    <span className="badge kind-badge ignored-badge" title={title}>
      <DashedCircleIcon size={KIND_SYMBOL_SIZE} />
      <span className="visually-hidden">{label}</span>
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
