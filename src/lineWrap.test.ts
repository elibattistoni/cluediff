import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { wrapExtension, wrapping } from "./lineWrap";

const wraps = (state: EditorState) =>
  state
    .facet(EditorView.contentAttributes)
    .some((attrs) => typeof attrs !== "function" && attrs.class === "cm-lineWrapping");

describe("Wrap lines", () => {
  it("turns wrapping on and off in a built editor", () => {
    let state = EditorState.create({ extensions: wrapping.of(wrapExtension(false)) });
    expect(wraps(state)).toBe(false);
    state = state.update({ effects: wrapping.reconfigure(wrapExtension(true)) }).state;
    expect(wraps(state)).toBe(true);
    state = state.update({ effects: wrapping.reconfigure(wrapExtension(false)) }).state;
    expect(wraps(state)).toBe(false);
  });

  // A hot reload of the file would make a new compartment (see lineWrap.ts).
  it("keeps its compartment out of the components' file", () => {
    const source: string = readFileSync(new URL("./DiffView.tsx", import.meta.url), "utf8");
    expect(source).not.toContain("new Compartment");
  });
});
