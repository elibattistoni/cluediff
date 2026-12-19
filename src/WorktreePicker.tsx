import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Backend, PickedRepo, RepoId, Worktree } from "./backend";
import { errorMessage, reviewStart, visibleText } from "./compare";
import { Button, Tag, WorktreeIcon } from "./ui";
import { nextIndex } from "./ui/keyboard";

interface Props {
  backend: Backend;
  repo: RepoId;
  onOpen: (picked: PickedRepo) => void;
  onCancel: () => void;
}

/** Start with the folder the request came from, even on a feature branch. */
export function initialRow(rows: Worktree[]): number {
  return Math.max(0, rows.findIndex((w) => w.opened));
}

/** A count is a real comparison. Run just one at a time, and stop scheduling
 * work as soon as the user chooses or closes. Never wait for it to open. */
export async function reviewDetails(
  backend: Backend,
  repo: RepoId,
  rows: Worktree[],
  stopped: () => boolean,
  report: (path: string, detail: string) => void,
) {
  for (const w of rows) {
    if (stopped()) return;
    let base = "";
    try {
      const start = await reviewStart(backend, repo, w);
      if (stopped() || !start) return;
      base = "A · " + start.label;
      report(w.path, base + " · Counting…");
      const count = await backend.changeCount(repo, start.side, w.path);
      if (!stopped()) report(w.path, base + " · " + count + (count === 1 ? " changed file" : " changed files"));
    } catch {
      if (!stopped()) report(w.path, base ? base + " · Count unavailable" : "Preview unavailable");
    }
  }
}

export function WorktreePicker({ backend, repo, onOpen, onCancel }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [rows, setRows] = useState<Worktree[]>([]);
  const [details, setDetails] = useState(new Map<string, string>());
  const [error, setError] = useState("");
  const [opening, setOpening] = useState(false);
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
      const picked = await backend.reviewWorktree(repo, w.path);
      if (live.current) onOpen(picked);
    } catch (reason) {
      if (!live.current) return;
      setOpening(false);
      setError(errorMessage(reason));
      setRows([]);
      // Never silently switch to the last remaining worktree after a failure.
      setAttempt((n) => n + 1);
    }
  };

  useEffect(() => {
    let stopped = false;
    backend.listWorktrees(repo).then((found) => {
      if (stopped) return;
      if (found.length === 1 && attempt === 0) void choose(found[0]);
      else if (!found.length) setError("No worktrees are available in this repository.");
      else {
        setDetails(new Map());
        setRows(found);
      }
    }, (reason) => {
      if (!stopped) setError(errorMessage(reason));
    });
    return () => { stopped = true; };
  }, [backend, repo, attempt]);

  useLayoutEffect(() => {
    if (rows.length) list.current?.querySelectorAll("button")[initialRow(rows)]?.focus();
  }, [rows]);

  useEffect(() => {
    if (opening || !rows.length) return;
    let stopped = false;
    void reviewDetails(backend, repo, rows, () => stopped, (path, detail) =>
      setDetails((before) => new Map(before).set(path, detail)),
    );
    return () => { stopped = true; };
  }, [backend, repo, rows, opening]);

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
        {rows.length ? "Which worktree do you want to review?" : "Review a worktree"}
      </h2>
      {rows.length > 0 && (
        <p>Sets A to the starting commit and B to the working folder, including local changes.</p>
      )}
      {error && <p role="alert">{error}</p>}
      <div className="review-list" ref={list}>
        {rows.map((w, index) => (
          <button
            key={w.path}
            type="button"
            aria-disabled={opening}
            onClick={() => void choose(w)}
            onKeyDown={(event) => {
              const to = nextIndex(event.key, index, rows.length, "vertical");
              if (to === null) return;
              event.preventDefault();
              list.current?.querySelectorAll("button")[to]?.focus();
            }}
          >
            <WorktreeIcon size={16} />
            <strong>{visibleText(w.branch ?? (w.head ? "Detached at " + w.head.slice(0, 7) : "No commits"))}</strong>
            {w.opened && <Tag>Current folder</Tag>}
            <span className="review-path">{visibleText(w.path)}</span>
            <span className="review-detail">{details.get(w.path) ?? "Finding starting commit…"}</span>
          </button>
        ))}
      </div>
      <footer>
        <span role="status">
          {opening ? "Opening…" : rows.length ? "↑ ↓ to move · Enter to review" : !error && "Looking for worktrees…"}
        </span>
        <Button disabled={opening} onClick={onCancel}>Cancel</Button>
      </footer>
    </dialog>
  );
}
