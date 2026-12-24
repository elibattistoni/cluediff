/**
 * A repo tab whose folder was deleted (CD-406): one message in place of the
 * tab's content, with a way to close the tab, or to read the folder again if
 * it is back.
 */
import type { Backend, RepoId } from "./backend";
import { visibleText } from "./compare";
import type { Gate } from "./gate";
import type { AsyncState } from "./useAsync";
import { Button } from "./ui";

/** The error `readOrGone` fails with when the folder is gone; never shown. */
const GONE = "folder-gone";

/**
 * Runs `read`; if it fails and the repository's folder no longer exists, the
 * error says that instead. One load, so the page never shows the read's own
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
    const ask = () => backend.folderGone(repo);
    // Without an answer, the read's error stands.
    if (await (gate ? gate.run(ask) : ask()).catch(() => false)) throw new Error(GONE);
    throw error;
  }
}

/**
 * Whether the tab's folder is gone, given whether it was before and the state
 * of reading the repository: a retry in between changes nothing.
 */
export function staysGone(gone: boolean, read: AsyncState<unknown>): boolean {
  if (read.status === "error") return read.error === GONE;
  return gone && read.status !== "ok";
}

export function FolderGone({
  path,
  onClose,
  onRetry,
}: {
  path: string;
  onClose: (fromKeyboard: boolean) => void;
  onRetry: () => void;
}) {
  return (
    <div className="empty folder-gone">
      <p role="status">
        This folder is gone: <code>{visibleText(path)}</code>
      </p>
      <p>Close this tab, or try again if the folder is back.</p>
      <p className="folder-gone-actions">
        {/* A click from the keyboard has no click count. */}
        <Button variant="primary" onClick={(event) => onClose(event.detail === 0)}>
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
