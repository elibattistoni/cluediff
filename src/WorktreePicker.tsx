import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Backend, RepoId, Worktree } from "./backend";
import { errorMessage, reviewStart, visibleBranch, visibleText } from "./compare";
import { Button, SideBadge, Tag } from "./ui";
import { nextIndex } from "./ui/keyboard";

interface Props {
  backend: Backend;
  repo: RepoId;
  onChoose: (path: string) => Promise<void>;
  onCancel: () => void;
}

/** Start with the folder the request came from, even on a feature branch. */
export function initialRow(rows: Worktree[]): number {
  return Math.max(0, rows.findIndex((w) => w.opened));
}

interface ReviewDetail {
  base: string;
  count?: string;
}

/** A count is a real comparison. Run just one at a time, and stop scheduling
 * work as soon as the user chooses or closes. Never wait for it to open. */
export async function reviewDetails(
  backend: Backend,
  repo: RepoId,
  rows: Worktree[],
  stopped: () => boolean,
  report: (path: string, detail: ReviewDetail) => void,
) {
  for (const w of rows) {
    if (stopped()) return;
    let base = "";
    try {
      const start = await reviewStart(backend, repo, w);
      if (stopped() || !start) return;
      base = start.label;
      report(w.path, { base, count: "Counting…" });
      const count = await backend.changeCount(repo, start.side, w.path);
      if (!stopped()) report(w.path, { base, count: count + (count === 1 ? " changed file" : " changed files") });
    } catch {
      if (!stopped()) report(w.path, base ? { base, count: "Count unavailable" } : { base: "Preview unavailable" });
    }
  }
}

export function WorktreePicker({ backend, repo, onChoose, onCancel }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [rows, setRows] = useState<Worktree[] | null>(null);
  const [details, setDetails] = useState(new Map<string, ReviewDetail>());
  const [error, setError] = useState("");
  const [opening, setOpening] = useState(false);
  // A stationary pointer over the dialog must not compete with the arrow keys.
  const [highlight, setHighlight] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const live = useRef(false);

  useLayoutEffect(() => {
    const node = dialog.current!;
    live.current = true;
    node.showModal();
    // Until the first row is ready, Enter must not activate Cancel.
    node.querySelector("h2")?.focus();
    return () => {
      live.current = false;
      node.close();
    };
  }, []);

  const choose = async (w: Worktree) => {
    if (opening) return;
    setOpening(true);
    try {
      await onChoose(w.path);
    } catch (reason) {
      if (!live.current) return;
      setOpening(false);
      setError(errorMessage(reason));
      setRows(null);
      setHighlight(null);
      setAttempt((n) => n + 1);
    }
  };

  useEffect(() => {
    let stopped = false;
    backend.listWorktrees(repo).then((found) => {
      if (stopped) return;
      if (!found.length) setError("No worktrees are available in this repository.");
      setDetails(new Map());
      setRows(found);
    }, (reason) => {
      if (stopped) return;
      setError(errorMessage(reason));
      setRows([]);
    });
    return () => { stopped = true; };
  }, [backend, repo, attempt]);

  useLayoutEffect(() => {
    if (rows?.length) list.current?.querySelectorAll("button")[initialRow(rows)]?.focus();
  }, [rows]);

  useEffect(() => {
    if (opening || !rows?.length) return;
    let stopped = false;
    void reviewDetails(backend, repo, rows, () => stopped, (path, detail) =>
      setDetails((before) => new Map(before).set(path, detail)),
    );
    return () => { stopped = true; };
  }, [backend, repo, rows, opening]);

  const hint = rows?.length === 1 ? "Enter to review" : "↑ ↓ to move · Enter to review";
  return (
    <dialog
      className="worktree-picker"
      ref={dialog}
      aria-labelledby="review-title"
      onCancel={(event) => {
        event.preventDefault();
        if (!opening) onCancel();
      }}
      onKeyDown={(event) => event.stopPropagation()}
    >
      <h2 id="review-title" tabIndex={-1}>
        Which worktree do you want to review?
      </h2>
      <p>Sets A to the starting commit and B to the working folder, including local changes.</p>
      {error && <p role="alert">{error}</p>}
      <div className="review-list" ref={list}>
        {rows === null && (
          <div className="review-loading" role="status">
            <span className="counting-lines" aria-hidden="true" />
            Looking for worktrees…
          </div>
        )}
        {rows?.map((w, index) => (
          <button
            key={w.path}
            type="button"
            aria-current={w.opened || undefined}
            className={highlight === w.path ? "highlight" : undefined}
            onMouseMove={() => setHighlight(w.path)}
            onMouseLeave={() => {
              if (highlight === w.path) setHighlight(null);
            }}
            onBlur={() => setHighlight(null)}
            aria-disabled={opening}
            onClick={() => void choose(w)}
            onKeyDown={(event) => {
              const to = nextIndex(event.key, index, rows.length, "vertical");
              if (to === null) return;
              event.preventDefault();
              list.current?.querySelectorAll("button")[to]?.focus();
              setHighlight(rows[to].path);
            }}
          >
            <strong>{visibleBranch(w.branch ?? (w.head ? "Detached at " + w.head.slice(0, 7) : "No commits"))}</strong>
            {w.opened && <Tag>Current folder</Tag>}
            <SideBadge side="A" />
            <span className="review-detail">{details.get(w.path)?.base ?? "Finding starting commit…"}</span>
            <SideBadge side="B" />
            <span className="review-path">{visibleText(w.path)}</span>
            <span className="review-count">{details.get(w.path)?.count}</span>
          </button>
        ))}
      </div>
      <footer>
        <span role="status">
          {opening ? "Opening…" : rows?.length ? hint : null}
        </span>
        <Button disabled={opening} onClick={onCancel}>Cancel</Button>
      </footer>
    </dialog>
  );
}
