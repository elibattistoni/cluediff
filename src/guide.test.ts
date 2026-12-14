import { describe, expect, it } from "vitest";
import outline from "../docs/guide/README.md?raw";
import { GUIDE_SECTIONS, guideAddress } from "./guide";

const [sections, links] = outline.split("### Links from the app");

describe("guide links", () => {
  it("builds the section's address on the guide page", () => {
    expect(guideAddress("what-ask-why-sends")).toBe("https://cluediff.com/guide/#what-ask-why-sends");
  });

  // Installed apps link to these anchors: each must stay a section of the guide,
  // listed in its "Links from the app" (the Rust list is checked the same way).
  it.each(GUIDE_SECTIONS)("#%s is a section of the guide and one of its links from the app", (anchor) => {
    expect(sections).toContain(`| \`${anchor}\` |`);
    expect(links).toContain(`\`#${anchor}\``);
  });
});
