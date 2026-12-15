import { useCallback, useState } from "react";
import type { Backend, PullRequests, PullsWhich, RepoId } from "./backend";
import { type AsyncState, useAsync } from "./useAsync";
import { UNFINISHED } from "./unfinished";

/** Which list shows, and how many times the user asked for each; 0 asks for nothing. */
export interface Asked extends Record<PullsWhich, number> {
  which: PullsWhich;
}

export const NOT_ASKED: Asked = { which: "open", open: 0, closed: 0 };

/** The list that shows is asked for again. */
export const askAgain = (asked: Asked): Asked => ({ ...asked, [asked.which]: asked[asked.which] + 1 });

/** `which` shows, and is asked for; nothing when it shows already. */
export const askFor = (asked: Asked, which: PullsWhich): Asked =>
  which === asked.which ? asked : askAgain({ ...asked, which });

export interface PullLists {
  which: PullsWhich;
  /** Shows the open or the closed ones. */
  choose: (which: PullsWhich) => void;
  /** The list that shows. */
  list: AsyncState<PullRequests>;
  /** Asks GitHub for it again. */
  ask: () => void;
  /** Changes each time a list is asked for. */
  asked: number;
}

/**
 * The PR tab's two lists, the open and the closed pull requests (T320). One
 * is asked for each time the user shows it or refreshes it, and never on its
 * own, since it goes to GitHub. Meanwhile its last answer shows.
 */
export function usePullLists(backend: Backend, repo: RepoId): PullLists {
  const [asked, setAsked] = useState(NOT_ASKED);
  const load = (which: PullsWhich) =>
    UNFINISHED && asked[which] > 0 ? () => backend.pullRequests(repo, which) : null;
  const open = useAsync(load("open"), [backend, repo], asked.open);
  const closed = useAsync(load("closed"), [backend, repo], asked.closed);
  return {
    which: asked.which,
    choose: useCallback((which) => setAsked((before) => askFor(before, which)), []),
    list: asked.which === "open" ? open : closed,
    ask: useCallback(() => setAsked(askAgain), []),
    asked: asked.open + asked.closed,
  };
}
