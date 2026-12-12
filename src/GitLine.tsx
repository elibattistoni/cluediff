/**
 * The line about git: which git the app uses and its version, or why none
 * can be used, with "Change git…" (the system's file picker) and, after a
 * choice, "Use automatic" (the app looks for git again). On the start
 * screen (small in the bottom-right corner while a git works, in the middle
 * when none does), and under "Couldn't read the repository", so a git that stops
 * working can be changed without leaving the repository.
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
 * first error until the repository reads fine again. A retry in between
 * (Refresh, or refreshing on its own) must not remove it: a picker it opened
 * would answer to nothing, and its error would be lost.
 */
export function gitLineStays(shown: boolean, read: AsyncState<unknown>["status"]): boolean {
  return read === "error" || (shown && read !== "ok");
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
  /** The start screen's line: in the corner unless no git can be used. */
  corner?: boolean;
}

/** What the line shows, given its state. */
export function GitLineView(props: GitLineViewProps) {
  const { info, problem, busy, onChange, onAutomatic, corner } = props;
  // In the corner only once a git is known to work: a missing or unusable one
  // stays where it is read.
  const quiet = corner && info?.git && !info.error;
  return (
    <div className={quiet ? "git-line git-line-corner" : "git-line"}>
      {info?.git && (
        <p className="muted path">
          {info.git.version} · {info.git.path}
        </p>
      )}
      {info?.error && <p className="error">{info.error}</p>}
      {problem && <p className="error">{problem}</p>}
      {info && (info.canChoose || info.chosen) && (
        <p className="git-actions">
          {info.canChoose && (
            <Button onClick={onChange} disabled={busy}>
              Change git…
            </Button>
          )}
          {info.chosen && (
            <Button onClick={onAutomatic} disabled={busy} title="Let ClueDiff find git again">
              Use automatic
            </Button>
          )}
        </p>
      )}
    </div>
  );
}

interface GitLineProps {
  backend: Backend;
  /** Called after the git in use changed (a choice, or back to automatic). */
  onChanged?: () => void;
  /** See `GitLineViewProps`. */
  corner?: boolean;
}

export function GitLine({ backend, onChanged, corner }: GitLineProps) {
  const [info, setInfo] = useState<GitInfo | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let current = true;
    backend.gitInfo().then(
      (loaded) => current && setInfo(loaded),
      (error: unknown) => current && setProblem(errorMessage(error)),
    );
    return () => {
      current = false;
    };
  }, [backend]);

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
    />
  );
}
