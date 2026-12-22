/**
 * The line about git: which git the app uses and its version, or why none
 * can be used, with "Change git…" (the system's file picker) and, after a
 * choice, "Use automatic" (the app looks for git again). On the start
 * screen (small in the bottom-right corner while a git works, in the middle
 * when none does), and under "Couldn't read the repository", so a git that stops
 * working can be changed without leaving the repository. If the repository
 * reads fine again while a change is under way, the line stays until that
 * change ends, and after a refusal until it is dismissed.
 * The backend checks every choice: see `src-tauri/src/git/which.rs`.
 */
import { useEffect, useState } from "react";
import type { Backend, GitInfo } from "./backend";
import type { AsyncState } from "./useAsync";
import { errorMessage } from "./compare";
import { Button } from "./ui";

/**
 * Whether the git line under a repository's error stays on screen, given
 * whether it is shown now and the state of reading the repository: from the
 * first error until the repository reads fine again. Neither a retry in
 * between (Refresh, or refreshing on its own) nor a read that succeeds may
 * remove a line that is `holding` a change under way or why it failed: the
 * picker it opened would answer to nothing, and its error would be lost.
 */
export function gitLineStays(shown: boolean, read: AsyncState<unknown>["status"], holding: boolean): boolean {
  return read === "error" || (shown && (read !== "ok" || holding));
}

interface GitLineViewProps {
  /** `null` while it loads. */
  info: GitInfo | null;
  /** Why the last change failed (or the first load), if it did. */
  problem: string | null;
  /** A change is under way: the buttons wait. */
  busy: boolean;
  onChange: () => void;
  onAutomatic: () => void;
  /**
   * Given once the repository reads fine again under a line that is still
   * shown: only the change is left then (what the line knew about git is from
   * before), and this dismisses why it failed.
   */
  onDismiss?: () => void;
  /** The start screen's line: in the corner unless no git can be used. */
  corner?: boolean;
}

/** What the line shows, given its state. */
export function GitLineView(props: GitLineViewProps) {
  const { info, problem, busy, onChange, onAutomatic, onDismiss, corner } = props;
  // In the corner only once a git is known to work: a missing or unusable one
  // stays where it is read.
  const quiet = corner && info?.git && !info.error;
  return (
    <div className={quiet ? "git-line git-line-corner" : "git-line"}>
      {!onDismiss && info?.git && (
        <p className="muted path">
          {info.git.version} · {info.git.path}
        </p>
      )}
      {!onDismiss && info?.error && <p className="error">{info.error}</p>}
      {problem && <p className="error">{problem}</p>}
      {((info && (info.canChoose || info.chosen)) || (onDismiss && problem)) && (
        <p className="git-actions">
          {info?.canChoose && (
            <Button onClick={onChange} disabled={busy}>
              Change git…
            </Button>
          )}
          {!onDismiss && info?.chosen && (
            <Button onClick={onAutomatic} disabled={busy} title="Let ClueDiff find git again">
              Use automatic
            </Button>
          )}
          {onDismiss && problem && <Button onClick={onDismiss}>Dismiss</Button>}
        </p>
      )}
    </div>
  );
}

interface GitLineProps {
  backend: Backend;
  /** Called after the git in use changed (a choice, or back to automatic). */
  onChanged?: () => void;
  /** The repository under whose error the line was shown reads fine again. */
  readsAgain?: boolean;
  /** Told whether a change is under way or why it failed is still shown (see `gitLineStays`). */
  onHold?: (holding: boolean) => void;
  /** See `GitLineViewProps`. */
  corner?: boolean;
}

export function GitLine({ backend, onChanged, readsAgain, onHold, corner }: GitLineProps) {
  const [info, setInfo] = useState<GitInfo | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Asked again when the repository stops reading again, under a line that
  // stayed: git may have changed since (e.g. from another tab).
  useEffect(() => {
    if (readsAgain) return;
    let current = true;
    backend.gitInfo().then(
      (loaded) => current && setInfo(loaded),
      // Never over why a change was refused: that one is still to be read.
      (error: unknown) => current && setProblem((shown) => shown ?? errorMessage(error)),
    );
    return () => {
      current = false;
    };
  }, [backend, readsAgain]);

  const holding = busy || problem !== null;
  useEffect(() => onHold?.(holding), [onHold, holding]);

  /** Runs a change; `null` (a cancelled picker) keeps what is shown. */
  const change = async (run: () => Promise<GitInfo | null>) => {
    setBusy(true);
    setProblem(null);
    try {
      const next = await run();
      if (next) {
        setInfo(next);
        onChanged?.();
      }
    } catch (error) {
      setProblem(errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <GitLineView
      info={info}
      problem={problem}
      busy={busy}
      corner={corner}
      onChange={() => void change(() => backend.chooseGit())}
      onAutomatic={() => void change(() => backend.useAutomaticGit())}
      onDismiss={readsAgain ? () => setProblem(null) : undefined}
    />
  );
}
