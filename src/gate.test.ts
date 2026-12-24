import { describe, expect, it, vi } from "vitest";
import type { FileId, LineCounts } from "./backend/types";
import { Gate } from "./gate";
import { LINE_COUNT_BATCH, countInBatches } from "./lineCounts";

/** Lets every promise already resolved run its callbacks. */
const settle = () => new Promise((resolve) => setTimeout(resolve));

/** A backend whose replies the test sends, one by one. */
function deferred() {
  const replies: (() => void)[] = [];
  const ask = vi.fn(
    (batch: FileId[]) =>
      new Promise<(LineCounts | null)[]>((resolve) => replies.push(() => resolve(batch.map(() => null)))),
  );
  return { ask, replies };
}

const ids = Array.from({ length: LINE_COUNT_BATCH * 2 + 1 }, (_, i) => `f${i}` as FileId);

describe("a hidden tab's gate", () => {
  it("asks in the same call while open, so hiding right after can't come between", () => {
    const gate = new Gate();
    const request = vi.fn(async () => 1);
    void gate.run(request);
    gate.set(false);
    expect(request).toHaveBeenCalledTimes(1);
  });

  it("holds a request while closed, and answers it once opened", async () => {
    const gate = new Gate();
    const request = vi.fn(async () => 1);
    gate.set(false);
    const answer = gate.run(request);
    await settle();
    expect(request).not.toHaveBeenCalled();
    gate.set(true);
    await expect(answer).resolves.toBe(1);
    expect(request).toHaveBeenCalledTimes(1);
  });

  it("holds the rest of the line counts while closed, and resumes them", async () => {
    const gate = new Gate();
    const { ask, replies } = deferred();
    const take = vi.fn();
    const done = countInBatches(ids, gate, () => false, ask, take);
    await settle();
    expect(ask).toHaveBeenCalledTimes(1);
    // Hidden while the first batch runs: its answer counts, the next waits.
    gate.set(false);
    replies[0]();
    await settle();
    expect(take).toHaveBeenCalledTimes(1);
    expect(ask).toHaveBeenCalledTimes(1);
    gate.set(true);
    await settle();
    expect(ask).toHaveBeenCalledTimes(2);
    replies[1]();
    await settle();
    replies[2]();
    await done;
    expect(take.mock.calls.map((call) => call[2])).toEqual([false, false, true]);
  });

  it("asks nothing for a comparison replaced while it waited", async () => {
    const gate = new Gate();
    gate.set(false);
    const { ask } = deferred();
    let stale = false;
    const done = countInBatches(ids, gate, () => stale, ask, vi.fn());
    stale = true;
    gate.set(true);
    await done;
    expect(ask).not.toHaveBeenCalled();
  });
});
