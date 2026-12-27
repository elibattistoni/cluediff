import { EditorSelection, EditorState, Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import {
  afterChoices,
  agentName,
  agentWithModel,
  askedLines,
  buttonLines,
  cannotAsk,
  cardTop,
  isDrag,
  keepInView,
  moveKey,
  cardTakesFocus,
  clearSelection,
  closesOnOutsideClick,
  DEFAULT_QUESTION,
  findLines,
  linesLabel,
  MAX_ASK_LINES,
  MAX_QUESTION_CHARS,
  nextPick,
  nextTicket,
  placeLeft,
  sameLines,
  saveChoice,
  scrollToShow,
  selectedLines,
  selectionEnd,
  sentNote,
  setAskedLines,
} from "./ask";
import type { AskLines } from "./backend";

const text = "one\ntwo\nthree\nfour\n";

/** An editor state with `text` and the selection `anchor`–`head`. */
function selecting(anchor: number, head = anchor, doc = text): EditorState {
  return EditorState.create({ doc, selection: EditorSelection.single(anchor, head) });
}

describe("selectionEnd", () => {
  it("is where the selection ends, made either way", () => {
    // "w" of "two": the button goes under that row, not the whole line.
    expect(selectionEnd(selecting(4, 6), { firstLine: 2, lastLine: 2 })).toBe(6);
    expect(selectionEnd(selecting(9, 1), { firstLine: 1, lastLine: 3 })).toBe(9);
  });

  it("is nothing when the selection ends at the start of the next line", () => {
    // A triple click on line two: the whole line, so under all of it.
    expect(selectionEnd(selecting(4, 8), { firstLine: 2, lastLine: 2 })).toBeNull();
  });

  it("is nothing for other lines, or no selection", () => {
    expect(selectionEnd(selecting(4, 6), { firstLine: 1, lastLine: 2 })).toBeNull();
    expect(selectionEnd(selecting(5), { firstLine: 2, lastLine: 2 })).toBeNull();
  });
});

describe("selectedLines", () => {
  it("is nothing for a cursor alone", () => {
    expect(selectedLines(selecting(5))).toBeNull();
  });

  it("covers every line the selection touches", () => {
    // "n" of "one" to "t" of "three".
    expect(selectedLines(selecting(1, 9))).toEqual({ firstLine: 1, lastLine: 3 });
    // Made backwards: the same lines.
    expect(selectedLines(selecting(9, 1))).toEqual({ firstLine: 1, lastLine: 3 });
    expect(selectedLines(selecting(4, 6))).toEqual({ firstLine: 2, lastLine: 2 });
  });

  it("leaves out a line the selection only reaches the start of", () => {
    // Line two whole, up to the start of line three (a triple click).
    expect(selectedLines(selecting(4, 8))).toEqual({ firstLine: 2, lastLine: 2 });
    expect(selectedLines(selecting(0, 8))).toEqual({ firstLine: 1, lastLine: 2 });
    // Everything: the empty last line isn't asked about.
    expect(selectedLines(selecting(0, text.length))).toEqual({ firstLine: 1, lastLine: 4 });
  });

  it("counts lines as the backend does, whatever ends them", () => {
    const mixed = "one\r\ntwo\rthree\n";
    const state = selecting(0, 0, mixed);
    expect(state.doc.lines).toBe(4);
    // "three" is line 3 after a `\r\n` and a lone `\r`.
    const three = state.doc.line(3);
    expect(state.doc.sliceString(three.from, three.to)).toBe("three");
  });
});

describe("nextPick", () => {
  const inA: AskLines = { side: "a", firstLine: 1, lastLine: 2 };

  it("takes the selection made last, on either side", () => {
    expect(nextPick(null, "a", { firstLine: 1, lastLine: 2 }, true)).toEqual(inA);
    expect(nextPick(inA, "b", { firstLine: 7, lastLine: 7 }, true)).toEqual({
      side: "b",
      firstLine: 7,
      lastLine: 7,
    });
  });

  it("drops it when that side's selection goes", () => {
    expect(nextPick(inA, "a", null, true)).toBeNull();
    expect(nextPick(inA, "a", null, false)).toBeNull();
    expect(nextPick(null, "b", null, true)).toBeNull();
  });

  it("drops it on a click or a key in the other side (CD-382)", () => {
    // A click in B (a cursor, no selection): A's pick goes, and its button.
    expect(nextPick(inA, "b", null, true)).toBeNull();
  });

  it("keeps it when the other side changes by itself", () => {
    // B's selection cleared for this pick, or B's file read again.
    expect(nextPick(inA, "b", null, false)).toEqual(inA);
  });
});

describe("clearSelection", () => {
  it("leaves a cursor where the selection ended, made either way", () => {
    expect(clearSelection(selecting(1, 9))).toEqual({ selection: EditorSelection.cursor(9) });
    expect(clearSelection(selecting(9, 1))).toEqual({ selection: EditorSelection.cursor(1) });
  });

  it("is nothing without a selection", () => {
    expect(clearSelection(selecting(5))).toBeNull();
  });
});

describe("the button while a card is open (CD-381)", () => {
  const card: AskLines = { side: "b", firstLine: 4, lastLine: 6 };
  const other: AskLines = { side: "b", firstLine: 10, lastLine: 12 };

  it("shows for a new selection, also with a card open", () => {
    expect(buttonLines(other, false, null)).toBe(other);
    expect(buttonLines(other, false, card)).toBe(other);
    // The same line numbers on the other side are other lines.
    const inA: AskLines = { ...card, side: "a" };
    expect(buttonLines(inA, false, card)).toBe(inA);
  });

  it("doesn't show for the open card's own lines, while selecting, or without a selection", () => {
    expect(buttonLines({ ...card }, false, card)).toBeNull();
    expect(buttonLines(other, true, card)).toBeNull();
    expect(buttonLines(null, false, card)).toBeNull();
  });

  it("compares lines by side and numbers", () => {
    expect(sameLines(card, { ...card })).toBe(true);
    expect(sameLines(card, { ...card, lastLine: 7 })).toBe(false);
    expect(sameLines(card, null)).toBe(false);
    expect(sameLines(undefined, undefined)).toBe(false);
  });
});

describe("closing the card on a click outside (CD-381)", () => {
  it("closes it when nothing would be lost", () => {
    expect(closesOnOutsideClick({ question: DEFAULT_QUESTION, phase: { kind: "compose" } })).toBe(
      true,
    );
  });

  it("keeps it with a typed question, a running ask, an answer or an error", () => {
    const answer = { text: "Because.", cutShort: false };
    expect(closesOnOutsideClick({ question: "Why here?", phase: { kind: "compose" } })).toBe(false);
    expect(closesOnOutsideClick({ question: DEFAULT_QUESTION, phase: { kind: "asking", ticket: 1, agent: "claude" } })).toBe(
      false,
    );
    expect(closesOnOutsideClick({ question: DEFAULT_QUESTION, phase: { kind: "answer", answer } })).toBe(false);
    expect(
      closesOnOutsideClick({
        question: DEFAULT_QUESTION,
        phase: { kind: "answer", answer, example: true },
      }),
    ).toBe(false);
    expect(closesOnOutsideClick({ question: DEFAULT_QUESTION, phase: { kind: "error", error: "x" } })).toBe(false);
  });
});

describe("where the card goes", () => {
  // Under the lines at 400, above them ending at 300, the diff ends at 1000.
  it("goes under the lines when it fits before the diff's end", () => {
    expect(cardTop(400, 300, 200, 1000, 0)).toBe(400);
    expect(cardTop(400, 300, 600, 1000, 0)).toBe(400);
  });

  it("goes above the lines when it would reach past the diff's end", () => {
    expect(cardTop(800, 700, 201, 1000, 0)).toBe(499);
    expect(cardTop(900, 880, 250, 1000, 600)).toBe(630);
  });

  it("stays under the lines when it fits above them neither", () => {
    expect(cardTop(120, 100, 250, 300, 0)).toBe(120);
  });

  it("stays under a long selection whose start is out of view", () => {
    // In view from 600 to 1000: the selection starts at 230, far above it.
    expect(cardTop(1000, 230, 26, 1000, 600)).toBe(1000);
    // Starting just in view, it goes above.
    expect(cardTop(1000, 640, 26, 1000, 600)).toBe(614);
  });
});

describe("placeLeft", () => {
  // A scrolling area 900 px wide, whose narrow side B has its text at 700.
  const left = (start: number, width: number) => placeLeft(start, width, 900, 8);

  it("is the start of the side's text when it fits there", () => {
    expect(left(60, 520)).toBe(60);
    expect(left(60, 80)).toBe(60);
  });

  it("moves the card left over A, but not its button (CD-446)", () => {
    expect(left(700, 520)).toBe(372);
    expect(left(700, 80)).toBe(700);
  });

  it("moves the button only by what is missing", () => {
    expect(left(830, 80)).toBe(812);
  });

  it("never starts before the left edge", () => {
    expect(placeLeft(60, 520, 400, 8)).toBe(8);
  });
});

describe("moving the card (CD-477)", () => {
  const view = { width: 900, height: 600 };
  const card = { width: 520, height: 200 };
  const at = (x: number, y: number, size = card, area = view) => keepInView({ x, y }, size, area, 8);

  it("puts it where it was dropped", () => {
    expect(at(100, 50)).toEqual({ x: 100, y: 50 });
  });

  it("keeps all of it in view, past each edge", () => {
    expect(at(-300, -40)).toEqual({ x: 8, y: 8 });
    expect(at(2000, 2000)).toEqual({ x: 372, y: 392 });
  });

  it("moves it up when an answer makes it taller, only as far as needed", () => {
    expect(at(100, 300, { width: 520, height: 250 })).toEqual({ x: 100, y: 300 });
    expect(at(100, 300, { width: 520, height: 400 })).toEqual({ x: 100, y: 192 });
  });

  it("brings it back in when the view gets smaller", () => {
    expect(at(372, 392, card, { width: 700, height: 300 })).toEqual({ x: 172, y: 92 });
  });

  it("keeps the header in view when the card is larger than the view", () => {
    expect(at(100, 100, card, { width: 400, height: 150 })).toEqual({ x: 8, y: 8 });
  });

  it("moves by the arrow keys, further with Shift", () => {
    const key = (name: string, held = {}) =>
      moveKey({ key: name, shiftKey: false, altKey: false, ctrlKey: false, metaKey: false, ...held });
    expect(key("ArrowLeft")).toEqual({ x: -16, y: 0 });
    expect(key("ArrowDown")).toEqual({ x: 0, y: 16 });
    expect(key("ArrowRight", { shiftKey: true })).toEqual({ x: 64, y: 0 });
    expect(key("ArrowUp", { shiftKey: true })).toEqual({ x: 0, y: -64 });
    expect(key("ArrowUp", { metaKey: true })).toBeNull();
    expect(key("Enter")).toBeNull();
  });

  it("takes a press as a drag only once the pointer has gone some way", () => {
    expect(isDrag({ x: 2, y: 2 })).toBe(false);
    expect(isDrag({ x: 0, y: -4 })).toBe(true);
  });
});

describe("scrolling to show the button or the card", () => {
  // In view from 600 to 1000; a line is about 22 px, so up to 30 px below the view.
  const show = (top: number, height: number) => scrollToShow(top, height, 600, 400, 30);

  it("doesn't scroll when it ends in view", () => {
    expect(show(900, 26)).toBe(0);
    expect(show(974, 26)).toBe(0);
  });

  it("scrolls by just what is missing when it ends below the view", () => {
    // Under a last line at the view's bottom edge (CD-369).
    expect(show(1004, 26)).toBe(30);
    expect(show(980, 26)).toBe(6);
    // Under a last line cut by the edge.
    expect(show(1030, 26)).toBe(56);
  });

  it("keeps its top in view when it is taller than the view", () => {
    expect(show(900, 700)).toBe(300);
  });

  it("doesn't scroll when its top is above the view", () => {
    expect(show(500, 600)).toBe(0);
  });

  it("doesn't scroll to it far below the view", () => {
    // Under a long wrapped line, or a selection that ends far from the user.
    expect(show(1031, 26)).toBe(0);
    expect(show(1804, 26)).toBe(0);
  });

  it("scrolls to a card opened far below the view, with no limit", () => {
    // Its button was above the lines, in view; the card goes under them.
    expect(scrollToShow(1500, 168, 600, 400, Number.POSITIVE_INFINITY)).toBe(668);
  });
});

describe("saving the choice of agent", () => {
  it("saves choices in the order they were made, and reads after them", async () => {
    const done: string[] = [];
    // The first save is the slower one: the second still waits for it.
    let finishFirst = () => {};
    const first = saveChoice(
      () =>
        new Promise<void>((resolve) => {
          finishFirst = () => {
            done.push("claude");
            resolve();
          };
        }),
    );
    const second = saveChoice(async () => {
      done.push("codex");
    });
    const read = afterChoices(async () => [...done]);
    await Promise.resolve();
    expect(done).toEqual([]);
    finishFirst();
    await Promise.all([first, second]);
    expect(done).toEqual(["claude", "codex"]);
    expect(await read).toEqual(["claude", "codex"]);
  });

  it("goes on after a save that fails", async () => {
    const failed = saveChoice(async () => {
      throw new Error("disk full");
    });
    await expect(failed).rejects.toThrow("disk full");
    let saved = false;
    await saveChoice(async () => {
      saved = true;
    });
    expect(saved).toBe(true);
  });
});

describe("the card's texts", () => {
  const one: AskLines = { side: "b", firstLine: 12, lastLine: 12 };
  const some: AskLines = { side: "a", firstLine: 12, lastLine: 18 };

  it("names the lines and their side", () => {
    expect(linesLabel(one)).toBe("line 12 of B");
    expect(linesLabel(some)).toBe("lines 12–18 of A");
  });

  it("says what is sent, where, and that nothing is sent before asking", () => {
    expect(sentNote("commit", "claude")).toBe(
      "Sends your question, these lines, the file, its path, its diff and B's commit message " +
        "to Claude Code (Sonnet), on your account, only when you ask.",
    );
  });

  it("names no commit message when B is a worktree", () => {
    expect(sentNote(null, "claude")).toBe(
      "Sends your question, these lines, the file, its path and its diff to Claude Code (Sonnet), " +
        "on your account, only when you ask.",
    );
  });

  it("names the title and description for a whole pull request", () => {
    expect(sentNote("pull", "claude")).toBe(
      "Sends your question, these lines, the file, its path, its diff and the pull request's title and " +
        "description to Claude Code (Sonnet), on your account, only when you ask.",
    );
  });

  it("names the agent chosen, with the model ClueDiff asks it for", () => {
    expect(agentName("claude")).toBe("Claude Code");
    expect(agentName("codex")).toBe("Codex");
    expect(agentWithModel("claude")).toBe("Claude Code (Sonnet)");
    expect(agentWithModel("codex")).toBe("Codex (GPT-6.2-Sol)");
    expect(sentNote("commit", "codex")).toContain("to Codex (GPT-6.2-Sol), on your account");
  });

  it("refuses too many lines, no question and a too long one", () => {
    expect(cannotAsk(one, "Why?")).toBeNull();
    const most: AskLines = { side: "b", firstLine: 1, lastLine: MAX_ASK_LINES };
    expect(cannotAsk(most, "Why?")).toBeNull();
    expect(cannotAsk({ ...most, lastLine: MAX_ASK_LINES + 1 }, "Why?")).toContain("at most 400 lines");
    expect(cannotAsk(one, "  \n ")).toBe("Type a question.");
    expect(cannotAsk(one, "é".repeat(MAX_QUESTION_CHARS))).toBeNull();
    expect(cannotAsk(one, "é".repeat(MAX_QUESTION_CHARS + 1))).toContain("longer than 2,000");
  });
});

describe("nextTicket", () => {
  it("numbers each ask", () => {
    const first = nextTicket();
    expect(nextTicket()).toBe(first + 1);
  });
});

describe("askedLines", () => {
  /** The lines marked in `state`. */
  function marked(state: EditorState): number[] {
    const lines: number[] = [];
    const marks = state.field(askedLines).iter();
    for (; marks.value; marks.next()) lines.push(state.doc.lineAt(marks.from).number);
    return lines;
  }
  const start = EditorState.create({ doc: text, extensions: askedLines });

  it("marks the asked lines and takes the marks off again", () => {
    expect(marked(start)).toEqual([]);
    const asked = start.update({ effects: setAskedLines.of({ firstLine: 2, lastLine: 3 }) }).state;
    expect(marked(asked)).toEqual([2, 3]);
    // Another ask replaces the marks.
    const moved = asked.update({ effects: setAskedLines.of({ firstLine: 4, lastLine: 4 }) }).state;
    expect(marked(moved)).toEqual([4]);
    expect(marked(moved.update({ effects: setAskedLines.of(null) }).state)).toEqual([]);
  });

  it("marks nothing for more lines than can be asked about", () => {
    const long = EditorState.create({
      doc: "line\n".repeat(MAX_ASK_LINES + 1),
      extensions: askedLines,
    });
    const most = long.update({
      effects: setAskedLines.of({ firstLine: 1, lastLine: MAX_ASK_LINES }),
    }).state;
    expect(marked(most)).toHaveLength(MAX_ASK_LINES);
    const over = most.update({
      effects: setAskedLines.of({ firstLine: 1, lastLine: MAX_ASK_LINES + 1 }),
    }).state;
    expect(marked(over)).toEqual([]);
  });

  it("stays within the text", () => {
    const asked = start.update({ effects: setAskedLines.of({ firstLine: 0, lastLine: 99 }) }).state;
    expect(marked(asked)).toEqual([1, 2, 3, 4, 5]);
  });
});

describe("cardTakesFocus", () => {
  /** A stand-in for an element that holds `inside`. */
  const holding = (...inside: object[]) => ({ contains: (other: object) => inside.includes(other) });
  const question = holding();
  const diff = holding();
  const card = holding(question);
  const body = holding(card, question, diff);

  it("takes the focus when the control that had it is gone", () => {
    // The question was sent: its field is removed, the focus is on the body.
    expect(cardTakesFocus(body, body, card)).toBe(true);
    expect(cardTakesFocus(null, body, card)).toBe(true);
  });

  it("keeps the focus that is inside the card", () => {
    expect(cardTakesFocus(question, body, card)).toBe(true);
  });

  it("leaves the focus where the user went meanwhile", () => {
    // Back in the diff while waiting: a late answer doesn't pull it away.
    expect(cardTakesFocus(diff, body, card)).toBe(false);
    expect(cardTakesFocus(diff, body, null)).toBe(false);
  });
});

describe("findLines", () => {
  const doc = Text.of(["a", "b", "c", "b", "c"]);

  it("finds the first place the lines appear one after another", () => {
    expect(findLines(doc, ["b", "c"])).toEqual({ firstLine: 2, lastLine: 3 });
    expect(findLines(doc, ["c"])).toEqual({ firstLine: 3, lastLine: 3 });
    expect(findLines(doc, ["c", "b", "c"])).toEqual({ firstLine: 3, lastLine: 5 });
  });

  it("is nothing when they aren't there, in that order, or whole", () => {
    expect(findLines(doc, ["c", "a"])).toBeNull();
    expect(findLines(doc, ["b", "c", "d"])).toBeNull();
    expect(findLines(doc, ["  b"])).toBeNull();
    expect(findLines(doc, ["bc"])).toBeNull();
    expect(findLines(doc, [])).toBeNull();
  });
});
