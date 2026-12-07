/**
 * The lane layout of the History tab's git graph (T210, from the T200
 * prototype): which column (lane) each commit's dot sits in, and which
 * lines cross its row. No React and no drawing, so it is easy to test and
 * to time.
 *
 * It reads the commits in the order of the list (children before their
 * parents, as `git log --topo-order` gives them; `list_commits` uses it) and
 * keeps one fact between rows: which commit each lane is waiting for. So
 * it lays out page after page as they load, each row once, and a row never
 * changes after it is drawn.
 *
 * Lanes are fixed columns: a line never moves sideways while it passes
 * rows, it only bends where it starts (at a merge) and where it ends (at
 * the commit it leads to). The branch shown keeps lane 0, since the
 * leftmost lane waiting for a commit is the one that goes on.
 *
 * Long lines can be cut (`cutAfter`, as gitk does with its arrowheads): a
 * line that has passed that many rows without reaching its commit ends
 * with a mark and frees its lane, and the commit it led to shows a mark
 * when it comes. Without it, a repository where branches split off long
 * before they are merged (git's own) needs over 100 lanes; see
 * docs/git-graph.md for the numbers.
 */

/** What the layout needs of a commit (the app's `Commit` has all of it). */
export interface GraphCommit {
  id: string;
  /** Full ids of the parents, first parent first. */
  parents: readonly string[];
  /** A shallow clone cut the history here: the parents are not in the list. */
  shallow?: boolean;
}

/**
 * One row of the graph. `through`, `joins` and `forks` are flat pairs
 * `lane, colour, lane, colour, …` (plain numbers, so 100,000 rows stay
 * small). A colour is a counter: the drawing takes it modulo its palette.
 */
export interface GraphRow {
  /** The lane of the commit's dot; 0 is the leftmost. */
  lane: number;
  /** The colour of the dot. */
  color: number;
  /** Lanes that pass the row, top to bottom, on their way to another commit. */
  through: number[];
  /** Lanes that end at this commit, coming from above: each a child's line. */
  joins: number[];
  /** Lines from the dot down to the lanes of the parents. */
  forks: number[];
  /** Lanes cut in this row: long lines that end here with a mark (see `cutAfter`). */
  cuts: number[];
  /** A line to this commit was cut further up: the dot shows a mark. */
  resumes: boolean;
  /**
   * The colour of that mark: the cut line's, which can differ from the
   * dot's when another line reaches the commit too (Codex review of PR #54).
   */
  resumeColor: number;
  /** Lanes the row uses: the rightmost one, plus 1. */
  width: number;
  /** A parent is listed above this commit (dates out of order): no line can reach it. */
  parentAbove: boolean;
  /**
   * The commit has two parents or more: the dot is a ring. From the
   * commit's parents, not the lines drawn: a merge where a shallow clone cut
   * the history, or whose parents got no lane (`maxLanes`), is still one.
   */
  merge: boolean;
}

export interface LaneOptions {
  /**
   * Cut a line once it has passed this many rows without reaching its
   * commit. None, or `Infinity`: every line is drawn to its end. Lane 0
   * (the branch shown) is never cut.
   */
  cutAfter?: number;
  /**
   * The most lanes a row may use, so the graph has a fixed width. When a
   * new line finds every lane taken, the line that has waited longest is
   * cut to make room. A merge with more parents than lanes gives the rest
   * no line at all: like a cut line, their commits show a mark when they
   * come (Codex review of PR #54). None, or `Infinity`: no limit.
   */
  maxLanes?: number;
}

export class LaneLayout {
  /** One row per commit, in the order they were added. */
  readonly rows: GraphRow[] = [];
  /** The widest row so far, in lanes. */
  maxWidth = 0;
  /** Commits that came after one of their parents. */
  parentsAbove = 0;

  /** The commit each lane waits for; `null`: the lane is free. No free lane at the end. */
  private lanes: (string | null)[] = [];
  /** The colour of each lane in use. */
  private colors: number[] = [];
  /** The row at which each lane got the line it holds now. */
  private since: number[] = [];
  /** The commits whose line was cut, with the line's colour. */
  private parked = new Map<string, number>();
  private readonly cutAfter: number;
  private readonly maxLanes: number;
  private nextColor = 0;
  /** The row of every commit laid out; also tells a parent that came before its child. */
  private index = new Map<string, number>();
  /** The commits laid out, in order: what `continues` compares a new list with. */
  private laid: GraphCommit[] = [];

  constructor(options: LaneOptions = {}) {
    this.cutAfter = options.cutAfter ?? Infinity;
    this.maxLanes = options.maxLanes ?? Infinity;
  }

  /** Lays out the next commits of the list. */
  add(commits: readonly GraphCommit[]): void {
    for (const commit of commits) {
      this.rows.push(this.place(commit));
      this.laid.push(commit);
    }
  }

  /** The row of a commit, if it was laid out. */
  rowOf(id: string): GraphRow | undefined {
    const at = this.index.get(id);
    return at === undefined ? undefined : this.rows[at];
  }

  /**
   * Whether `commits` starts with the list laid out so far, so only the
   * rest needs `add`: the same commits, each with the same `shallow` mark,
   * since fetching a shallow clone deeper keeps the ids but moves the cut
   * (Codex review of PR #54). The History list keeps its commit objects
   * from page to page, so most compare as the same object.
   */
  continues(commits: readonly GraphCommit[]): boolean {
    const { laid } = this;
    if (commits.length < laid.length) return false;
    for (let i = 0; i < laid.length; i++) {
      const [a, b] = [laid[i], commits[i]];
      if (a !== b && (a.id !== b.id || Boolean(a.shallow) !== Boolean(b.shallow))) return false;
    }
    return true;
  }

  private place(commit: GraphCommit): GraphRow {
    const { lanes, colors, since, parked, cutAfter } = this;
    const row = this.rows.length;
    const through: number[] = [];
    const joins: number[] = [];
    const cuts: number[] = [];
    let width = lanes.length;

    // The lanes waiting for this commit end here; the leftmost one goes on.
    let lane = -1;
    for (let i = 0; i < lanes.length; i++) {
      const waits = lanes[i];
      if (waits === null) continue;
      if (waits === commit.id) {
        joins.push(i, colors[i]);
        if (lane < 0) lane = i;
        else lanes[i] = null;
      } else if (i > 0 && row - since[i] >= cutAfter) {
        // A long line: it ends here, and its commit is remembered.
        cuts.push(i, colors[i]);
        if (!parked.has(waits)) parked.set(waits, colors[i]);
        lanes[i] = null;
      } else {
        through.push(i, colors[i]);
      }
    }
    const cutColor = parked.get(commit.id);
    const resumes = cutColor !== undefined;
    if (resumes) parked.delete(commit.id);
    // No lane waited: a branch tip, in a new colour, or a commit whose line
    // was cut, in that line's colour. It takes the first free lane.
    if (lane < 0) {
      lane = this.newLane(0, row, through, cuts);
      colors[lane] = cutColor ?? this.nextColor++;
    }
    const color = colors[lane];
    lanes[lane] = null;

    const forks: number[] = [];
    let parentAbove = false;
    const parents = commit.shallow ? [] : commit.parents;
    for (let k = 0; k < parents.length; k++) {
      const parent = parents[k];
      if (this.index.has(parent)) {
        parentAbove = true;
        continue;
      }
      let to = lanes.indexOf(parent);
      if (k === 0) {
        // The first parent goes on in the commit's lane, unless a lane on
        // the left waits for it already: then this lane ends in that one.
        if (to < 0 || to > lane) {
          lanes[lane] = parent;
          to = lane;
        }
      } else if (to < 0) {
        // A merged branch gets the nearest free lane on the right, in a new colour.
        to = this.newLane(lanes[lane] === null ? lane : lane + 1, row, through, cuts);
        if (to >= this.maxLanes) {
          // No lane left (more parents than lanes): no line, as if cut at once.
          if (!parked.has(parent)) parked.set(parent, this.nextColor++);
          continue;
        }
        lanes[to] = parent;
        colors[to] = this.nextColor++;
      }
      // A lane that just got a line is not a long line yet.
      since[to] = row;
      forks.push(to, colors[to]);
    }

    width = Math.max(width, lanes.length, lane + 1);
    while (lanes.length > 0 && lanes[lanes.length - 1] === null) lanes.pop();
    colors.length = lanes.length;
    since.length = lanes.length;

    this.index.set(commit.id, row);
    if (parentAbove) this.parentsAbove++;
    if (width > this.maxWidth) this.maxWidth = width;
    return {
      lane,
      color,
      through: packed(through),
      joins: packed(joins),
      forks: packed(forks),
      cuts: packed(cuts),
      resumes,
      resumeColor: cutColor ?? color,
      width,
      parentAbove,
      merge: commit.parents.length > 1,
    };
  }

  /**
   * A lane for a new line: the first free one from `from` on. Past
   * `maxLanes`, a free one on the left instead; and when none is free, the
   * lane of the line that has waited longest, which is cut in this row
   * (moved from `through` to `cuts`). Lane 0 and lines that changed in this
   * row are never cut: with nothing to cut, a lane past the limit (which
   * a merge's parent doesn't take, see `place`).
   */
  private newLane(from: number, row: number, through: number[], cuts: number[]): number {
    const { lanes, since, parked, maxLanes } = this;
    let lane = this.freeLane(from);
    if (lane < maxLanes) return lane;
    const left = this.freeLane(0);
    if (left < maxLanes) return left;
    let oldest = -1;
    for (let k = 0; k < through.length; k += 2) {
      const i = through[k];
      if (i === 0 || since[i] === row) continue;
      if (oldest < 0 || since[i] < since[through[oldest]]) oldest = k;
    }
    if (oldest < 0) return lane;
    const [cut, color] = through.splice(oldest, 2);
    const waits = lanes[cut];
    if (waits !== null && !parked.has(waits)) parked.set(waits, color);
    cuts.push(cut, color);
    lane = cut;
    lanes[lane] = null;
    return lane;
  }

  /** The first free lane from `from` on; the one after the last when none is free. */
  private freeLane(from: number): number {
    const { lanes } = this;
    for (let i = from; i < lanes.length; i++) if (lanes[i] === null) return i;
    return lanes.length;
  }
}

const NONE: number[] = [];

/**
 * The list as it is kept in a row: an array grown with `push` holds room
 * for 17 numbers or more, which over 100,000 rows is most of the memory.
 * A copy holds just its numbers, and every empty list is the same one.
 */
function packed(list: number[]): number[] {
  return list.length === 0 ? NONE : list.slice();
}

/**
 * The layout of `commits`: `before` with the new commits added when
 * `commits` continues its list (the next page arrived), else a new one
 * with `options`. Pass `null` to change the options of a list.
 */
export function layoutOf(
  before: LaneLayout | null,
  commits: readonly GraphCommit[],
  options: LaneOptions = {},
): LaneLayout {
  const layout = before?.continues(commits) ? before : new LaneLayout(options);
  layout.add(commits.slice(layout.rows.length));
  return layout;
}
