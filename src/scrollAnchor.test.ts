import { describe, expect, it, vi } from "vitest";
import { lineMapper, mapLine, restoreSide } from "./scrollAnchor";
import { cpuMs } from "./testing/cpuMs";

const lines = (...items: string[]) => items.join("\n") + "\n";
const file = lines("one", "two", "three", "four", "five", "six", "seven", "eight");

describe("mapLine", () => {
  it("keeps the line of an unchanged text", () => {
    expect(mapLine(file, file, 5)).toBe(5);
  });

  it("keeps the line when the change is below it", () => {
    const after = lines("one", "two", "three", "four", "five", "six", "SEVEN", "eight", "nine");
    expect(mapLine(file, after, 5)).toBe(5);
  });

  it("follows the line down when lines are added above it", () => {
    const after = lines("zero", "half", "one", "two", "three", "four", "five", "six", "seven", "eight");
    // "five" was line 5, now line 7.
    expect(mapLine(file, after, 5)).toBe(7);
  });

  it("follows the line up when lines are removed above it", () => {
    const after = lines("one", "four", "five", "six", "seven", "eight");
    expect(mapLine(file, after, 5)).toBe(3);
  });

  it("goes to the line that replaced it when the line itself changed", () => {
    const after = lines("zero", "one", "two", "three", "four", "FIVE", "SIX", "seven", "eight");
    expect(mapLine(file, after, 5)).toBe(6);
    expect(mapLine(file, after, 6)).toBe(7);
    expect(mapLine(file, after, 7)).toBe(8);
  });

  it("goes to where a deleted line was", () => {
    const after = lines("one", "two", "three", "four", "seven", "eight");
    expect(mapLine(file, after, 5)).toBe(5);
    expect(mapLine(file, after, 7)).toBe(5);
  });

  it("stays within the new text when its end was removed", () => {
    expect(mapLine(file, lines("one", "two"), 7)).toBe(3);
    expect(mapLine(file, "", 7)).toBe(1);
  });

  it("matches lines whatever their line breaks", () => {
    const crlf = file.split("\n").join("\r\n");
    const after = "zero\r\n" + crlf;
    expect(mapLine(crlf, after, 5)).toBe(6);
  });

  it("clamps a line number past the old text", () => {
    expect(mapLine(lines("one"), lines("zero", "one"), 40)).toBe(3);
  });
});

describe("mapLine with sparse edits", () => {
  // One line in 25 changed: a diff with the view's limits gave up on these
  // and called the whole range one change (line 500 → 3, line 2,050 → 3).
  const sparse = (length: number) => {
    const before = Array.from({ length }, (_, i) => `const value_${i} = "static contents";`);
    const after = before.map((line, i) => (i % 25 === 2 ? line.replace("static", "UPDATE") : line));
    return { before: before.join("\n"), after };
  };

  it("keeps an unchanged line where it is", () => {
    const { before, after } = sparse(1_000);
    expect(mapLine(before, after.join("\n"), 500)).toBe(500);
    const large = sparse(4_100);
    expect(mapLine(large.before, large.after.join("\n"), 2_050)).toBe(2_050);
  });

  it("follows it when lines were added far above", () => {
    const { before, after } = sparse(4_100);
    expect(mapLine(before, ["// one", "// two", ...after].join("\n"), 2_050)).toBe(2_052);
  });
});

describe("mapLine in a large repetitive file", () => {
  // 120,000 identical lines with both ends edited: a full diff took 2.7 s.
  const repeated = Array.from({ length: 120_000 }, () => "repeated imported module entry");
  const before = ["old start", ...repeated, "old end"].join("\n");
  const after = ["new start", "one more", ...repeated, "new end"].join("\n");

  it("maps a line inside the repeated block, quickly", () => {
    // The diff's time limit on the clock stopped (see lineDiff.test.ts).
    vi.spyOn(Date, "now").mockReturnValue(0);
    let mapped = { line: 0, same: false };
    const ms = cpuMs(() => {
      const map = lineMapper(before, after);
      // Any line of the block looks the same: one near its old place.
      mapped = map(60_000);
    });
    vi.restoreAllMocks();
    expect(mapped.same).toBe(true);
    expect(Math.abs(mapped.line - 60_001)).toBeLessThanOrEqual(1);
    expect(ms).toBeLessThan(500);
  });
});

describe("mapLine with a duplicated block", () => {
  it("keeps a line in its own copy when lines are added at the end", () => {
    const block = ["-3", "-2", "-1", "anchor", "+1", "+2", "+3"];
    const numbered = (n: number, label: string) => Array.from({ length: n }, (_, i) => label + i);
    const before = [
      "old header", ...numbered(500, "initial "), "begin first", ...block, "end first",
      ...numbered(400, "gap "), "begin second", ...block, "end second",
    ];
    const after = ["new header", ...before.slice(1), ...numbered(500, "appended ")];
    // Line 506 is the first copy's "anchor"; the second copy's is line 915.
    expect(lineMapper(before.join("\n"), after.join("\n"))(506)).toEqual({ line: 506, same: true });
    expect(lineMapper(before.join("\n"), after.join("\n"))(915)).toEqual({ line: 915, same: true });
  });
});

describe("lineMapper", () => {
  it("says whether the line itself is unchanged", () => {
    const after = lines("zero", "one", "two", "three", "four", "FIVE", "six", "seven", "eight");
    const map = lineMapper(file, after);
    expect(map(4)).toEqual({ line: 5, same: true });
    expect(map(5)).toEqual({ line: 6, same: false });
    expect(map(6)).toEqual({ line: 7, same: true });
    expect(map(7)).toEqual({ line: 8, same: true });
  });

  it("maps every line of an unchanged text to itself", () => {
    expect(lineMapper(file, file)(3)).toEqual({ line: 3, same: true });
  });
});

describe("restoreSide", () => {
  const top = { line: 1, offset: 0 };
  it("prefers B", () => {
    expect(restoreSide({ a: top, b: top }, { a: "x", b: "y" })).toBe("b");
    expect(restoreSide({ a: null, b: top }, { a: "x", b: "y" })).toBe("b");
  });

  it("uses A when B had a spacer at the top", () => {
    expect(restoreSide({ a: top, b: null }, { a: "x", b: "y" })).toBe("a");
  });

  it("uses A when B has no text any more (the file was deleted)", () => {
    expect(restoreSide({ a: top, b: top }, { a: "x", b: "" })).toBe("a");
    // Without A's line, or without A's text, B stays.
    expect(restoreSide({ a: null, b: top }, { a: "x", b: "" })).toBe("b");
    expect(restoreSide({ a: top, b: top }, { a: "", b: "" })).toBe("b");
  });

  it("has nothing to show without a top line", () => {
    expect(restoreSide({ a: null, b: null }, { a: "x", b: "y" })).toBeNull();
  });
});
