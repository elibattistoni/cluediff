import { describe, expect, it } from "vitest";
import outline from "../docs/guide/README.md?raw";
import { GUIDE_SECTIONS, guideAddress } from "./guide";

/** The rows of the table under `heading`, up to the next heading: each row's cells. */
function table(heading: string): string[][] {
  const lines = outline.split("\n");
  const rows: string[][] = [];
  for (const line of lines.slice(lines.indexOf(heading) + 1)) {
    if (line.startsWith("#")) break;
    if (!line.startsWith("|") || line.startsWith("| ---")) continue;
    rows.push(line.replace(/^\||\|$/g, "").split("|").map((cell) => cell.trim()));
  }
  return rows.slice(1); // the header row
}

describe("guide links", () => {
  it("builds the section's address on the guide page", () => {
    expect(guideAddress("what-ask-why-sends")).toBe("https://cluediff.com/guide/#what-ask-why-sends");
  });

  // Installed apps link to these anchors: "Links from the app" lists exactly
  // the app's sections, and each one is a section of the guide (the Rust list
  // is checked the same way).
  it("links only to sections the guide's outline lists for the app", () => {
    const sections = table("## The sections").map((row) => row[1].replace(/`/g, ""));
    const linked = table("### Links from the app")
      .map((row) => /^`#([^`]+)`$/.exec(row[1])?.[1])
      .filter((anchor) => anchor !== undefined);
    expect([...linked].sort()).toEqual([...GUIDE_SECTIONS].sort());
    for (const anchor of GUIDE_SECTIONS) expect(sections).toContain(anchor);
  });
});
