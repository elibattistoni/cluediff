/**
 * A repo tab whose folder was deleted (CD-406), or leads to another one than
 * the user opened (CD-377): one message in place of the tab's content, with a
 * way to close the tab, or to read the folder again if it is back.
 */
import type { Backend, FolderState, RepoId } from "./backend";
import { visibleText } from "./compare";
import type { Gate } from "./gate";
import type { AsyncState } from "./useAsync";
import { Button } from "./ui";

/** What is wrong with the tab's folder itself. */
export type FolderProblem = Exclude<FolderState, "here">;

/** The errors `readOrGone` fails with for these; never shown. */
const ERRORS: Record<FolderProblem, string> = { gone: "folder-gone", elsewhere: "folder-elsewhere" };

/**
 * Runs `read`; if it fails and the repository's folder no longer exists, or
 * leads elsewhere, the error says that instead. One load, so the page never shows the read's own
 * error first. A closed `gate` (the tab is hidden) holds the question back.
 */
export async function readOrGone<T>(
  backend: Backend,
  repo: RepoId,
  read: () => Promise<T>,
  gate?: Gate,
): Promise<T> {
  try {
    return await read();
  } catch (error) {
    const ask = () => backend.folderState(repo);
    // Without an answer, the read's error stands.
    const state = await (gate ? gate.run(ask) : ask()).catch(() => "here" as const);
    throw state === "here" ? error : new Error(ERRORS[state]);
  }
}

/**
 * What is wrong with the tab's folder (`null`: nothing), given what was
 * before and the state of reading the repository: a retry in between changes
 * nothing.
 */
export function folderProblem(before: FolderProblem | null, read: AsyncState<unknown>): FolderProblem | null {
  if (read.status === "error") {
    if (read.error === ERRORS.gone) return "gone";
    return read.error === ERRORS.elsewhere ? "elsewhere" : null;
  }
  return read.status === "ok" ? null : before;
}

export function FolderGone({
  problem,
  path,
  onOpen,
  onClose,
  onRetry,
}: {
  problem: FolderProblem;
  path: string;
  /** Asks for a folder with the system's picker: only that approves one. */
  onOpen: () => void;
  onClose: (fromKeyboard: boolean) => void;
  onRetry: () => void;
}) {
  const elsewhere = problem === "elsewhere";
  return (
    <div className="empty folder-gone">
      <p role="status">
        {elsewhere ? "This folder now leads somewhere else: " : "This folder is gone: "}
        <code>{visibleText(path)}</code>
      </p>
      <p>
        {elsewhere
          ? "It led to another folder when you opened it, so ClueDiff doesn't read it. If you didn't expect this, check what replaced it first. To see what's there now, open it again."
          : "Close this tab, or try again if the folder is back."}
      </p>
      <p className="folder-gone-actions">
        {elsewhere && (
          <Button variant="primary" onClick={onOpen}>
            Open repository…
          </Button>
        )}
        {/* A click from the keyboard has no click count. */}
        <Button variant={elsewhere ? undefined : "primary"} onClick={(event) => onClose(event.detail === 0)}>
          Close tab
        </Button>
        {/* Never disabled: a disabled button would lose the keyboard focus. */}
        <Button onClick={onRetry}>
          Try again
        </Button>
      </p>
    </div>
  );
}
