/**
 * What one row of the git graph draws, rendered to HTML without a browser:
 * the colours, the width, and nothing the content security policy blocks.
 */
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { GraphCell, LANE_WIDTH, UncommittedCell } from "./GraphCell";
import { LaneLayout } from "./lanes";

/** `"M: A S"` reads: commit M with the parents A and S. */
function rows(...lines: string[]) {
  const layout = new LaneLayout({ maxLanes: 6, cutAfter: 40 });
  layout.add(
    lines.map((line) => {
      const [id, parents = ""] = line.split(":");
      return { id: id.trim(), parents: parents.split(" ").filter(Boolean) };
    }),
  );
  return layout.rows;
}

const draw = (row: ReturnType<typeof rows>[number], lanes = 2) =>
  renderToStaticMarkup(<GraphCell row={row} lanes={lanes} height={48} />);

describe("GraphCell", () => {
  // M merges S into the branch shown; S and its line are another branch.
  const [merge, side, main, base] = rows("M: B S", "S: A", "B: A", "A");

  it("draws the branch shown in colour 0 and the other lines in 1 to 4", () => {
    const html = draw(merge);
    expect(html).toContain('class="graph-line graph-line-0"');
    expect(html).toContain('class="graph-line graph-line-1"');
    expect(html).toContain("graph-dot graph-dot-0 merge");
    expect(draw(side)).toContain("graph-dot graph-dot-1");
    expect(draw(main)).toContain("graph-dot graph-dot-0");
    // Two lines end at A: the branch shown's and the merged branch's.
    expect(draw(base)).toMatch(/graph-line-0.*graph-line-1/);
  });

  it("cycles the other lines through colours 1 to 4", () => {
    const dot = (color: number) => {
      const row = { ...side, color, through: [], joins: [], forks: [], cuts: [] };
      return /graph-dot-(\d)/.exec(draw(row))?.[1];
    };
    expect([1, 2, 3, 4, 5, 8, 9].map(dot)).toEqual(["1", "2", "3", "4", "1", "4", "1"]);
  });

  it("is as wide as the graph column and hidden from screen readers", () => {
    const html = draw(main, 3);
    expect(html).toContain(`width="${3 * LANE_WIDTH}"`);
    expect(html).toContain('height="48"');
    expect(html).toContain('aria-hidden="true"');
  });

  it("draws a merge as a ring even when none of its lines are drawn", () => {
    const layout = new LaneLayout();
    layout.add([{ id: "M", parents: ["gone1", "gone2"], shallow: true }]);
    const html = draw(layout.rows[0]);
    expect(html).toContain("merge");
    expect(html).not.toContain("<path");
  });

  it("draws a resumed line's arrow in the cut line's colour, inside the cell", () => {
    // Codex review of PR #54, round 2: C's line from M is parked (2 lanes),
    // then X reaches C with a live line in the last lane.
    const layout = new LaneLayout({ maxLanes: 2 });
    layout.add(
      ["M: A B C", "A: R", "B: R", "X: C", "C: R", "R"].map((line) => {
        const [id, parents = ""] = line.split(":");
        return { id: id.trim(), parents: parents.split(" ").filter(Boolean) };
      }),
    );
    const c = layout.rows[4];
    expect(c).toMatchObject({ lane: 1, resumes: true, resumeColor: 2, color: 3, joins: [1, 3] });
    const html = draw(c, 2);
    // The arrow, left of the dot (x 18 - 5), in colour 2; the line from above in colour 3.
    expect(html).toMatch(/class="graph-line graph-line-2" d="M13 /);
    expect(html).toContain('class="graph-line graph-line-3" d="M18 0V24"');
    const xs = [...html.matchAll(/[ML](\d+(?:\.\d+)?) /g)].map((m) => Number(m[1]));
    expect(Math.max(...xs)).toBeLessThanOrEqual(2 * LANE_WIDTH);
  });

  it("joins the uncommitted changes' ring to the last commit with a dashed line", () => {
    const ring = renderToStaticMarkup(<UncommittedCell lane={0} lanes={2} height={48} />);
    expect(ring).toContain('class="graph-line graph-line-0 graph-pending" d="M6 30V48"');
    expect(ring).toContain('class="graph-uncommitted" cx="6" cy="24" r="4.5"');
    const last = renderToStaticMarkup(<GraphCell row={merge} lanes={2} height={48} pending />);
    expect(last).toContain('graph-pending" d="M6 0V19"');
    expect(draw(merge)).not.toContain("graph-pending");
    expect(ring + last).not.toContain("style");
  });

  it("uses no inline style, which the content security policy would block", () => {
    for (const row of [merge, side, main, base]) expect(draw(row)).not.toContain("style");
  });
});
