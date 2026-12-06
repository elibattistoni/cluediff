import { GitLog, type GitLogEntry } from "@tomplum/react-git-log";
import { CommitGraph, type Commit as CommitGraphCommit } from "commit-graph";
import { useMemo } from "react";
import type { Commit } from "../../../src/backend";
import { COMMIT_ROW_HEIGHT } from "../../../src/history";
import { LANE_WIDTH } from "./GraphCell";

/*
 * The two libraries measured for T200, each given the same commits as our
 * own layout. Both are whole components (graph and commit rows together):
 * neither can draw only a graph column for the app's own list, so each
 * takes the panel's place here.
 */

/** The lane colours of proto.css (dark theme), for the libraries' own colour props. */
const COLORS = ["#7aa2ff", "#3ddc97", "#ff8a2a", "#b89bff", "#85d8ff", "#ff6b81", "#ffc857", "#9aa1b3"];

/** The id of the scrolling box around a library: `commit-graph` looks it up to load more. */
export const LIBRARY_BOX = "proto-library";

/**
 * `commit-graph` 2.4.0 (liuliu-dev/CommitGraph, used by DoltHub), with its
 * "infinite scroll": it asks for more near the end and keeps every row in
 * the page.
 */
export function CommitGraphView({ commits, more, onMore }: { commits: Commit[]; more: boolean; onMore: () => void }) {
  const mapped = useMemo<CommitGraphCommit[]>(
    () =>
      commits.map((c) => ({
        sha: c.id,
        commit: { author: { name: c.author, date: c.date }, message: c.summary },
        parents: c.parents.map((sha) => ({ sha })),
      })),
    [commits],
  );
  const heads = useMemo(() => (commits.length > 0 ? [{ name: "main", commit: { sha: commits[0].id } }] : []), [commits]);
  return (
    <CommitGraph.WithInfiniteScroll
      commits={mapped}
      branchHeads={heads}
      loadMore={onMore}
      hasMore={more}
      parentID={LIBRARY_BOX}
      graphStyle={{ commitSpacing: COMMIT_ROW_HEIGHT, branchSpacing: LANE_WIDTH, nodeRadius: 3, branchColors: COLORS }}
    />
  );
}

/**
 * `@tomplum/react-git-log` 3.5.1, with its HTML grid or its canvas graph
 * and its own table of commits. It takes the whole list of entries.
 */
export function ReactGitLogView({ commits, canvas }: { commits: Commit[]; canvas: boolean }) {
  const entries = useMemo<GitLogEntry[]>(
    () =>
      commits.map((c) => ({
        hash: c.id,
        branch: "refs/heads/main",
        parents: [...c.parents],
        message: c.summary,
        committerDate: c.date,
        authorDate: c.date,
        author: { name: c.author },
      })),
    [commits],
  );
  return (
    <GitLog entries={entries} currentBranch="main" colours={COLORS} defaultGraphWidth={8 * LANE_WIDTH}>
      {canvas ? <GitLog.GraphCanvas2D /> : <GitLog.GraphHTMLGrid />}
      <GitLog.Table />
    </GitLog>
  );
}
