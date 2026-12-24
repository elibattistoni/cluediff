import { useEffect, useState } from "react";
import type { Backend, ChangedFile, ComparisonId, FileId, LineCounts } from "./backend/types";
import type { Gate } from "./gate";

/** Files asked for in one call: small, so the first counts show within a few seconds. */
export const LINE_COUNT_BATCH = 25;
/**
 * Files that get counts, the first ones of the list: a file costs the app
 * about 0.12 s (see docs/testing.md, "Line counts"), so a very long list shows
 * counts only for its first files.
 */
export const LINE_COUNT_LIMIT = 300;

/** The counts known so far, by file id; `null` for a file that has none (binary, too large). */
export type CountsById = ReadonlyMap<FileId, LineCounts | null>;

const NO_COUNTS: CountsById = new Map();

/** The counts of one comparison, as far as they have arrived. */
interface Found {
  comparison: ComparisonId;
  /** What was compared (repository, sides, Ignored): a Refresh compares the same again. */
  sides: string;
  counts: CountsById;
  /** No more answers will come. */
  done: boolean;
}

/**
 * What shows for a new comparison until its own answers arrive: the last
 * counts of the same sides, so a Refresh doesn't empty the rows. Only for
 * files that will be counted again (`ids`), so no old number stays for good.
 */
export function keptCounts(
  last: { sides: string; counts: CountsById } | null,
  sides: string,
  ids: readonly FileId[],
): CountsById {
  if (last === null || last.sides !== sides) return NO_COUNTS;
  return new Map(
    ids.flatMap((id) => {
      const counts = last.counts.get(id);
      return counts === undefined ? [] : [[id, counts] as const];
    }),
  );
}

/**
 * Asks for `ids`' counts, `LINE_COUNT_BATCH` at a time, and hands each
 * answer to `take`, until `stale`. A batch waits while `gate` is closed; one
 * already asked for still counts. Fails with the call that failed.
 */
export async function countInBatches(
  ids: readonly FileId[],
  gate: Gate | undefined,
  stale: () => boolean,
  ask: (batch: FileId[]) => Promise<(LineCounts | null)[]>,
  take: (batch: FileId[], answer: (LineCounts | null)[], done: boolean) => void,
): Promise<void> {
  for (let i = 0; i < ids.length; i += LINE_COUNT_BATCH) {
    const batch = ids.slice(i, i + LINE_COUNT_BATCH);
    // Stale by the time the gate opens: nothing is asked.
    const next = () => (stale() ? Promise.resolve([]) : ask(batch));
    const answer = await (gate ? gate.run(next) : next());
    if (stale()) return;
    take(batch, answer, i + LINE_COUNT_BATCH >= ids.length);
  }
}

/**
 * Counts for the files of `comparison`, asked in the background after the
 * list is shown, `LINE_COUNT_BATCH` files at a time in the list's order, so
 * the list never waits for them. Each answer replaces what `keptCounts` kept
 * from the last comparison of the same `sides`. A failed call leaves the rest
 * without counts (they are an extra, never an error). `counting` is true
 * while answers are still to come. A closed `gate` (the tab is hidden) holds
 * the next batch back.
 */
export function useLineCounts(
  backend: Backend,
  comparison: ComparisonId | null,
  sides: string,
  files: readonly ChangedFile[],
  gate?: Gate,
): { counts: CountsById; counting: boolean } {
  const [found, setFound] = useState<Found | null>(null);
  useEffect(() => {
    if (comparison === null) return;
    let stale = false;
    const ids = files.slice(0, LINE_COUNT_LIMIT).map((f) => f.id);
    /** This comparison's own answers, without the kept ones. */
    const fresh = new Map<FileId, LineCounts | null>();
    setFound((last) => ({
      comparison,
      sides,
      counts: keptCounts(last, sides, ids),
      done: ids.length === 0,
    }));
    countInBatches(
      ids,
      gate,
      () => stale,
      (batch) => backend.lineCounts(comparison, batch),
      (batch, answer, done) => {
        batch.forEach((id, k) => fresh.set(id, answer[k] ?? null));
        setFound((last) => ({
          comparison,
          sides,
          counts: new Map([...(last?.counts ?? NO_COUNTS), ...fresh]),
          done,
        }));
      },
    ).catch(() => {
      // Drop the kept numbers too: they would never be updated.
      if (!stale) setFound({ comparison, sides, counts: new Map(fresh), done: true });
    });
    return () => {
      stale = true;
    };
  }, [backend, comparison, sides, files, gate]);
  return {
    counts: found !== null && found.sides === sides ? found.counts : NO_COUNTS,
    counting:
      comparison !== null && files.length > 0 && !(found?.comparison === comparison && found.done),
  };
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

/**
 * A text's lines, each with its newline: a last line without one differs
 * from the same line with one, as in git. An empty text has no lines.
 */
function splitLines(text: string): string[] {
  return text === "" ? [] : text.split(/(?<=\n)/);
}
