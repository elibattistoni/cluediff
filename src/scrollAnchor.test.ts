import { describe, expect, it } from "vitest";
import { lineMapper, mapLine, restoreSide } from "./scrollAnchor";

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

  it("goes to the start of the change when the line itself changed", () => {
    const after = lines("zero", "one", "two", "three", "four", "FIVE", "SIX", "seven", "eight");
    expect(mapLine(file, after, 5)).toBe(6);
    expect(mapLine(file, after, 6)).toBe(6);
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
  // One line in 25 changed, under the view's own diff limits: CodeMirror's
  // chunks merge all of it into one change past their scan limit.
  const config = { scanLimit: 500, timeout: 2000 };
  const before = Array.from({ length: 1_000 }, (_, i) => `const value_${i} = "static contents";`);
  const after = before.map((line, i) => (i % 25 === 2 ? line.replace("static", "UPDATE") : line));

  it("keeps an unchanged line where it is", () => {
    expect(mapLine(before.join("\n"), after.join("\n"), 500, config)).toBe(500);
  });

  it("follows it when lines were added far above", () => {
    const added = ["// one", "// two", ...after];
    expect(mapLine(before.join("\n"), added.join("\n"), 500, config)).toBe(502);
  });
});

describe("mapLine with more distinct lines than symbols", () => {
  it("still follows the line, through CodeMirror's chunks", () => {
    const many = Array.from({ length: 70_000 }, (_, i) => `line ${i}`);
    const after = ["new first line", ...many];
    expect(mapLine(many.join("\n"), after.join("\n"), 40_000)).toBe(40_001);
  });
});

describe("lineMapper", () => {
  it("says whether the line itself is unchanged", () => {
    const after = lines("zero", "one", "two", "three", "four", "FIVE", "six", "seven", "eight");
    const map = lineMapper(file, after);
    expect(map(4)).toEqual({ line: 5, same: true });
    expect(map(5)).toEqual({ line: 6, same: false });
    expect(map(6)).toEqual({ line: 7, same: true });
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
