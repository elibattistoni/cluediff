import { useEffect, useState } from "react";
import type { Backend, ChangedFile, ComparisonId, FileId, LineCounts } from "./backend/types";

/** Files asked for in one call: small, so the first counts show within a few seconds. */
export const LINE_COUNT_BATCH = 25;
/**
 * Files that get counts, the first ones of the list: a file costs the app
 * about 0.12 s (see the README's "Line counts"), so a very long list shows
 * counts only for its first files.
 */
export const LINE_COUNT_LIMIT = 300;

/** The counts known so far, by file id; `null` for a file that has none (binary, too large). */
export type CountsById = ReadonlyMap<FileId, LineCounts | null>;

const NO_COUNTS: CountsById = new Map();

/**
 * Counts for the files of `comparison`, asked in the background after the
 * list is shown, `LINE_COUNT_BATCH` files at a time in the list's order, so
 * the list never waits for them. The map grows as each answer arrives; a
 * failed call leaves the rest without counts (they are an extra, never an
 * error). Empty for another comparison than the one being counted.
 */
export function useLineCounts(
  backend: Backend,
  comparison: ComparisonId | null,
  files: readonly ChangedFile[],
): CountsById {
  const [found, setFound] = useState<{ comparison: ComparisonId; counts: CountsById } | null>(
    null,
  );
  useEffect(() => {
    if (comparison === null) return;
    let stale = false;
    const ids = files.slice(0, LINE_COUNT_LIMIT).map((f) => f.id);
    let counts: CountsById = new Map();
    setFound({ comparison, counts });
    (async () => {
      for (let i = 0; i < ids.length && !stale; i += LINE_COUNT_BATCH) {
        const batch = ids.slice(i, i + LINE_COUNT_BATCH);
        let answer: (LineCounts | null)[];
        try {
          answer = await backend.lineCounts(comparison, batch);
        } catch {
          return;
        }
        if (stale) return;
        const next = new Map(counts);
        batch.forEach((id, k) => next.set(id, answer[k] ?? null));
        counts = next;
        setFound({ comparison, counts });
      }
    })();
    return () => {
      stale = true;
    };
  }, [backend, comparison, files]);
  return found !== null && found.comparison === comparison ? found.counts : NO_COUNTS;
}

/** What a row says to screen readers and in its tooltip: "3 lines added, 1 removed". */
export function countsLabel({ added, removed }: LineCounts): string {
  const plural = (n: number) => (n === 1 ? "line" : "lines");
  return `${added} ${plural(added)} added, ${removed} removed`;
}

/**
 * Lines `next` adds and removes against `old`, like `git diff --numstat` on
 * plain text: the lines the two share in order (longest common subsequence)
 * stay, the rest count. For the demo; the desktop app asks git. Past
 * 4 million line pairs it counts every old line removed and every new one
 * added.
 */
export function countChangedLines(old: string, next: string): LineCounts {
  const a = splitLines(old);
  const b = splitLines(next);
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA--;
    endB--;
  }
  const x = a.slice(start, endA);
  const y = b.slice(start, endB);
  if (x.length * y.length > 4_000_000) return { added: y.length, removed: x.length };
  // lengths[i][j]: the common subsequence of x[i..] and y[j..].
  const lengths = Array.from({ length: x.length + 1 }, () => new Array<number>(y.length + 1).fill(0));
  for (let i = x.length - 1; i >= 0; i--) {
    for (let j = y.length - 1; j >= 0; j--) {
      lengths[i][j] =
        x[i] === y[j] ? lengths[i + 1][j + 1] + 1 : Math.max(lengths[i + 1][j], lengths[i][j + 1]);
    }
  }
  const common = lengths[0][0];
  return { added: y.length - common, removed: x.length - common };
}

/** A text's lines: a last line without a newline counts, an empty text has none. */
function splitLines(text: string): string[] {
  if (text === "") return [];
  const lines = text.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  return lines;
}
