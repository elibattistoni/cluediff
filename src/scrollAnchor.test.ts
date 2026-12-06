import { describe, expect, it } from "vitest";
import { anchorSide, mapLine } from "./scrollAnchor";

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

describe("anchorSide", () => {
  it("anchors on B unless only A has text", () => {
    expect(anchorSide("a", "b")).toBe("b");
    expect(anchorSide("", "added")).toBe("b");
    expect(anchorSide("deleted", "")).toBe("a");
    expect(anchorSide("", "")).toBe("b");
  });
});
