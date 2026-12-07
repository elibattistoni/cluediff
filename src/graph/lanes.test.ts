import { describe, expect, it } from "vitest";
import { type GraphCommit, LaneLayout, type LaneOptions, layoutOf } from "./lanes";

/** `"M: A S"` reads: commit M with the parents A and S. */
function commits(...lines: string[]): GraphCommit[] {
  return lines.map((line) => {
    const [id, parents = ""] = line.split(":");
    return { id: id.trim(), parents: parents.split(" ").filter(Boolean) };
  });
}

function layout(...lines: string[]): LaneLayout {
  return layoutWith({}, ...lines);
}

function layoutWith(options: LaneOptions, ...lines: string[]): LaneLayout {
  const made = new LaneLayout(options);
  made.add(commits(...lines));
  return made;
}

describe("LaneLayout", () => {
  it("keeps a history without branches in lane 0", () => {
    const { rows, maxWidth } = layout("C: B", "B: A", "A");
    expect(rows.map((r) => r.lane)).toEqual([0, 0, 0]);
    expect(maxWidth).toBe(1);
    // The tip has no line from above; the first commit has none going down.
    expect(rows[0]).toMatchObject({ joins: [], forks: [0, 0] });
    expect(rows[1]).toMatchObject({ joins: [0, 0], forks: [0, 0], through: [] });
    expect(rows[2]).toMatchObject({ joins: [0, 0], forks: [] });
  });

  it("gives a merged branch the next lane and a new colour, and ends it in the main lane", () => {
    // M merges S, which split off at F. The main line is listed first.
    const { rows, maxWidth } = layout("M: A S", "A: F", "S: F", "F");
    expect(rows.map((r) => r.lane)).toEqual([0, 0, 1, 0]);
    expect(maxWidth).toBe(2);
    expect(rows[0].forks).toEqual([0, 0, 1, 1]);
    // A's row: the side lane passes by.
    expect(rows[1]).toMatchObject({ through: [1, 1], forks: [0, 0] });
    // S's row: the main lane passes by, and S's line bends into it (it waits for F already).
    expect(rows[2]).toMatchObject({ through: [0, 0], joins: [1, 1], forks: [0, 0] });
    expect(rows[3]).toMatchObject({ joins: [0, 0], width: 1 });
  });

  it("keeps the main line in lane 0 when the side branch is listed first", () => {
    const { rows } = layout("M: A S", "S: F", "A: F", "F");
    expect(rows.map((r) => r.lane)).toEqual([0, 1, 0, 0]);
    // Both lanes wait for F and end at it; F sits in the leftmost.
    expect(rows[2].forks).toEqual([0, 0]);
    expect(rows[3]).toMatchObject({ lane: 0, joins: [0, 0, 1, 1] });
  });

  it("gives every parent of a merge with 4 parents its own lane", () => {
    const { rows, maxWidth } = layout("M: A B C D", "A: R", "B: R", "C: R", "D: R", "R");
    expect(rows[0].forks).toEqual([0, 0, 1, 1, 2, 2, 3, 3]);
    expect(maxWidth).toBe(4);
    // B, C and D bend into lane 0, which waits for R since A.
    expect(rows.slice(1, 5).map((r) => r.lane)).toEqual([0, 1, 2, 3]);
    expect(rows[5]).toMatchObject({ lane: 0, joins: [0, 0] });
  });

  it("uses a lane again once its branch has ended, in a new colour", () => {
    const { rows, maxWidth } = layout("M2: M1 T", "T: M1", "M1: A S", "S: A", "A");
    expect(maxWidth).toBe(2);
    expect(rows[0].forks).toEqual([0, 0, 1, 1]);
    expect(rows[2].forks).toEqual([0, 0, 1, 2]);
    expect(rows[3]).toMatchObject({ lane: 1, color: 2 });
  });

  it("puts a second branch tip in the first free lane", () => {
    // Two branches listed together: X is not reachable from B.
    const { rows } = layout("B: A", "X: A", "A");
    expect(rows.map((r) => r.lane)).toEqual([0, 1, 0]);
    expect(rows[1]).toMatchObject({ joins: [], forks: [0, 0], color: 1 });
  });

  it("marks a commit listed after its parent, and leaves no lane waiting for ever", () => {
    // C's date is before its parent B's: plain `git log` can list B first.
    const made = layout("T: B", "B: A", "C: B", "A");
    expect(made.rows[2]).toMatchObject({ lane: 1, parentAbove: true, forks: [] });
    expect(made.parentsAbove).toBe(1);
    expect(made.rows[3]).toMatchObject({ lane: 0, width: 1 });
  });

  it("ends the lane at a commit where a shallow clone cut the history", () => {
    const made = new LaneLayout();
    made.add([
      { id: "B", parents: ["A"] },
      { id: "A", parents: ["gone"], shallow: true },
    ]);
    expect(made.rows[1]).toMatchObject({ lane: 0, forks: [] });
  });

  it("starts a second first commit's history in a lane of its own", () => {
    const { rows } = layout("M: A O2", "A: R", "O2: O1", "O1", "R");
    expect(rows.map((r) => r.lane)).toEqual([0, 0, 1, 1, 0]);
    expect(rows[3]).toMatchObject({ forks: [], through: [0, 0] });
  });

  it("cuts a line that passed `cutAfter` rows, and marks its commit when it comes", () => {
    // S's line starts at M (row 0); rows 1 and 2 pass, and it is cut in row 2.
    const { rows, maxWidth } = layoutWith({ cutAfter: 2 }, "M: A S", "A: B", "B: C", "C: D", "S: D", "D");
    expect(rows[1]).toMatchObject({ through: [1, 1], cuts: [] });
    expect(rows[2]).toMatchObject({ through: [], cuts: [1, 1], width: 2 });
    expect(rows[3]).toMatchObject({ width: 1, resumes: false });
    // S comes without a lane: the first free one, in its line's colour, with the mark.
    expect(rows[4]).toMatchObject({ lane: 1, color: 1, joins: [], resumes: true, forks: [0, 0] });
    expect(maxWidth).toBe(2);
    // Without the cut, the line passes all three rows.
    expect(layout("M: A S", "A: B", "B: C", "C: D", "S: D", "D").rows[3].through).toEqual([1, 1]);
  });

  it("never cuts lane 0, the branch shown", () => {
    const { rows } = layoutWith({ cutAfter: 1 }, "M: X S", "S: S2", "S2: S3", "S3: R", "X: R", "R");
    expect(rows[3]).toMatchObject({ lane: 1, through: [0, 0], cuts: [] });
    expect(rows[4]).toMatchObject({ lane: 0, joins: [0, 0], resumes: false });
  });

  it("cuts the line that waited longest when a new line finds `maxLanes` lanes taken", () => {
    const { rows, maxWidth } = layoutWith(
      { maxLanes: 2 },
      "M1: M2 S1",
      "M2: B S2",
      "S2: B",
      "B: R",
      "S1: R",
      "R",
    );
    // S2 needs a lane and both are taken: S1's line is cut and S2 gets its lane.
    expect(rows[1]).toMatchObject({ through: [], cuts: [1, 1], forks: [0, 0, 1, 2], width: 2 });
    expect(rows[2]).toMatchObject({ lane: 1, color: 2 });
    expect(rows[4]).toMatchObject({ lane: 1, color: 1, resumes: true, joins: [] });
    expect(maxWidth).toBe(2);
  });

  it("gives a merge's parents past `maxLanes` no line, and marks them when they come", () => {
    // Codex review of PR #54: an octopus merge used to put dots outside the column.
    const { rows, maxWidth } = layoutWith({ maxLanes: 2 }, "M: A B C", "A: R", "B: R", "C: R", "R");
    expect(rows[0]).toMatchObject({ forks: [0, 0, 1, 1], merge: true });
    expect(rows[3]).toMatchObject({ lane: 1, color: 2, resumes: true, joins: [] });
    expect(rows.every((r) => r.lane < 2)).toBe(true);
    expect(maxWidth).toBe(2);
  });

  it("keeps every dot of a merge of 8 parents within 6 lanes", () => {
    const sides = ["P1", "P2", "P3", "P4", "P5", "P6", "P7"];
    const { rows, maxWidth } = layoutWith(
      { maxLanes: 6, cutAfter: 40 },
      `M: A ${sides.join(" ")}`,
      "A: R",
      ...sides.map((p) => `${p}: R`),
      "R",
    );
    expect(rows.every((r) => r.lane < 6)).toBe(true);
    expect(maxWidth).toBe(6);
    expect(rows.filter((r) => r.resumes)).toHaveLength(2);
  });

  it("makes a merge a ring from its parents, also where a shallow clone cut it", () => {
    const made = new LaneLayout();
    made.add([
      { id: "B", parents: ["M"] },
      { id: "M", parents: ["gone1", "gone2"], shallow: true },
    ]);
    expect(made.rows[1]).toMatchObject({ forks: [], merge: true });
    expect(made.rows[0].merge).toBe(false);
  });

  it("lays out page after page like the whole list at once", () => {
    const all = commits("M2: M1 T", "T: M1", "M1: A S", "S: A", "A: R", "R");
    const whole = new LaneLayout();
    whole.add(all);
    const paged = new LaneLayout();
    paged.add(all.slice(0, 2));
    paged.add(all.slice(2, 3));
    paged.add(all.slice(3));
    expect(paged.rows).toEqual(whole.rows);
  });
});

describe("layoutOf", () => {
  const all = commits("C: B", "B: A", "A");

  it("adds only the new commits when the list grew at its end", () => {
    const first = layoutOf(null, all.slice(0, 2));
    const firstRow = first.rows[0];
    const second = layoutOf(first, all);
    expect(second).toBe(first);
    expect(second.rows).toHaveLength(3);
    expect(second.rows[0]).toBe(firstRow);
  });

  it("starts again when the list is another one", () => {
    const first = layoutOf(null, all);
    const other = layoutOf(first, commits("Z: B", "B: A", "A"));
    expect(other).not.toBe(first);
    expect(other.rows).toHaveLength(3);
    // Shorter than what was laid out: another list too.
    expect(layoutOf(first, all.slice(0, 1))).not.toBe(first);
  });

  it("starts again when a shallow clone was fetched deeper: the same ids, the cut moved", () => {
    // Codex review of PR #54: the old layout kept the cut commit without its line down.
    const cut = [{ id: "B", parents: ["A"] }, { id: "A", parents: ["R"], shallow: true }];
    const first = layoutOf(null, cut);
    expect(first.rows[1].forks).toEqual([]);
    const deeper = [{ id: "B", parents: ["A"] }, { id: "A", parents: ["R"] }];
    const again = layoutOf(first, deeper);
    expect(again).not.toBe(first);
    expect(again.rows[1].forks).toEqual([0, 0]);
    // Equal commits that are other objects (a Refresh): the layout stays.
    expect(layoutOf(again, deeper.map((c) => ({ ...c })))).toBe(again);
  });
});
