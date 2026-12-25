import type { GraphRow } from "./lanes";

/** The width of one lane, in px (Elisa's choice, 7 Dec 2026). */
export const LANE_WIDTH = 12;
/**
 * The colours a line can have (Elisa's choice, 7 Dec 2026): 0, the branch
 * shown (the layout's first colour: the tip's first-parent line), in
 * accent; 1 to 4, the other lines, in turn, in the graph's own soft hues.
 * `--graph-0` … in tokens.css; `.graph-line-0` … in App.css.
 */
export const LANE_COLORS = 5;

/** The colour class of a layout colour (a counter): 0 stays 0, the others cycle through 1 to 4. */
const tone = (color: number) => (color === 0 ? 0 : 1 + ((color - 1) % (LANE_COLORS - 1)));

/** The radius of the corner where a line bends into another lane: half a lane. */
const BEND = LANE_WIDTH / 2;

/**
 * The graph of one row: an SVG as tall as the row, with the lines that
 * cross it and the commit's dot. Rows are drawn one by one, as the virtual
 * list shows them: a line meets its next piece at the row's edge, at the
 * same x. No inline styles and no `<style>` tag, so the app's content
 * security policy (`default-src 'self'`) allows it.
 *
 * `lanes` is the width of the graph column, in lanes; a row that uses more
 * is cut at the edge. `pending`: the row above is "Uncommitted changes", so
 * a dashed line comes down to the dot from its ring.
 */
export function GraphCell({
  row,
  lanes,
  height,
  pending = false,
}: {
  row: GraphRow;
  lanes: number;
  height: number;
  pending?: boolean;
}) {
  const mid = height / 2;
  const x = (lane: number) => lane * LANE_WIDTH + LANE_WIDTH / 2;
  const dot = x(row.lane);
  // One path per colour, however many lines the row has.
  const paths: string[] = Array.from({ length: LANE_COLORS }, () => "");
  const draw = (color: number, d: string) => {
    paths[tone(color)] += d;
  };

  for (let k = 0; k < row.through.length; k += 2) {
    draw(row.through[k + 1], `M${x(row.through[k])} 0V${height}`);
  }
  let fromAbove = false;
  for (let k = 0; k < row.joins.length; k += 2) {
    const from = x(row.joins[k]);
    if (from === dot) {
      fromAbove = true;
      draw(row.joins[k + 1], `M${from} 0V${mid}`);
    } else {
      // Down the lane, then a rounded corner and along the row to the dot.
      const toward = dot > from ? BEND : -BEND;
      draw(row.joins[k + 1], `M${from} 0V${mid - BEND}Q${from} ${mid} ${from + toward} ${mid}H${dot}`);
    }
  }
  for (let k = 0; k < row.forks.length; k += 2) {
    const to = x(row.forks[k]);
    if (to === dot) {
      draw(row.forks[k + 1], `M${to} ${mid}V${height}`);
    } else {
      // Along the row from the dot, then a rounded corner and down the lane.
      const toward = to > dot ? BEND : -BEND;
      draw(row.forks[k + 1], `M${dot} ${mid}H${to - toward}Q${to} ${mid} ${to} ${mid + BEND}V${height}`);
    }
  }
  // A cut line stops above the middle, with a small arrowhead pointing down.
  for (let k = 0; k < row.cuts.length; k += 2) {
    const at = x(row.cuts[k]);
    draw(row.cuts[k + 1], `M${at} 0V${mid - 6}M${at - 3} ${mid - 10}L${at} ${mid - 6}L${at + 3} ${mid - 10}`);
  }
  // The commit a cut line led to: a short stub with an arrowhead pointing up,
  // in the cut line's colour. Beside a line from above: on its right, or on
  // its left in the last lane, so the arrowhead stays inside the cell.
  if (row.resumes) {
    const side = dot + 5 + 3 <= lanes * LANE_WIDTH ? 5 : -5;
    const at = fromAbove ? dot + side : dot;
    draw(row.resumeColor, `M${at} ${mid - 6}V${mid - 15}M${at - 3} ${mid - 11}L${at} ${mid - 15}L${at + 3} ${mid - 11}`);
  }

  const merge = row.merge;
  const dotColor = tone(row.color);
  return (
    <svg className="graph-cell" width={lanes * LANE_WIDTH} height={height} aria-hidden="true">
      {pending && <path className="graph-line graph-line-0 graph-pending" d={`M${dot} 0V${mid - 5}`} />}
      {paths.map((d, color) => (d ? <path key={color} className={`graph-line graph-line-${color}`} d={d} /> : null))}
      <circle
        className={`graph-dot graph-dot-${dotColor}${merge ? " merge" : ""}${row.parentAbove ? " odd" : ""}`}
        cx={dot}
        cy={mid}
        r={merge ? 3.5 : 4}
      />
    </svg>
  );
}

/**
 * The mark of the "Uncommitted changes" row: a dashed ring, and a dashed
 * line down to the last commit, in lane `lane` of the next row.
 */
export function UncommittedCell({ lane, lanes, height }: { lane: number; lanes: number; height: number }) {
  const x = lane * LANE_WIDTH + LANE_WIDTH / 2;
  const mid = height / 2;
  return (
    <svg className="graph-cell" width={lanes * LANE_WIDTH} height={height} aria-hidden="true">
      <path className="graph-line graph-line-0 graph-pending" d={`M${x} ${mid + 6}V${height}`} />
      <circle className="graph-uncommitted" cx={x} cy={mid} r={4.5} />
    </svg>
  );
}
