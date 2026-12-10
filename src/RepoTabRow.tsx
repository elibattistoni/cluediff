import type { KeyboardEvent, RefObject } from "react";
import type { PickedRepo, RepoId } from "./backend";
import { splitPath, visibleText } from "./compare";
import { tabShortcutLabel } from "./repoTabs";
import { CloseIcon } from "./ui";
import { nextIndex, tabStopIndex } from "./ui/keyboard";

/**
 * The repo tabs: one per open repository, named after its folder (the full
 * path in the tooltip), with a close button. A WAI-ARIA tab list with one
 * Tab stop: Left/Right (wrapping), Home and End move and show a tab at
 * once; Delete or Backspace closes the focused one. The close buttons are
 * for the pointer only (no Tab stop), so the list holds only tabs.
 */
export function RepoTabRow({
  tabs,
  shown,
  mac,
  tabId,
  panelId,
  onShow,
  onClose,
  rowRef,
}: {
  tabs: readonly PickedRepo[];
  shown: RepoId | null;
  mac: boolean;
  tabId: (id: RepoId) => string;
  panelId: (id: RepoId) => string;
  onShow: (id: RepoId) => void;
  onClose: (id: RepoId) => void;
  rowRef: RefObject<HTMLDivElement | null>;
}) {
  if (tabs.length === 0) return null;
  const selected = tabs.findIndex((tab) => tab.id === shown);
  const tabStop = tabStopIndex(selected, tabs.length);
  const buttons = () => [...(rowRef.current?.querySelectorAll<HTMLElement>("[role=tab]") ?? [])];
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const focused = buttons().indexOf(event.target as HTMLElement);
    if (focused < 0) return;
    if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      onClose(tabs[focused].id);
      // The focus goes to the tab shown next, or the button after the row.
      requestAnimationFrame(() => {
        const left = buttons();
        (left[Math.min(focused, left.length - 1)] ?? rowRef.current?.nextElementSibling)?.focus?.();
      });
      return;
    }
    const to = nextIndex(event.key, focused, tabs.length, "horizontal", true);
    if (to === null) return;
    event.preventDefault();
    onShow(tabs[to].id);
    buttons()[to]?.focus();
  };
  return (
    <div className="repo-tabs" role="tablist" aria-label="Repositories" ref={rowRef} onKeyDown={onKeyDown}>
      {tabs.map((tab, index) => {
        const name = visibleText(splitPath(tab.path).name);
        const shortcut = tabShortcutLabel(index, mac);
        const isShown = tab.id === shown;
        return (
          <div key={tab.id} className={isShown ? "repo-tab shown" : "repo-tab"} role="presentation">
            <button
              type="button"
              role="tab"
              className="repo-tab-name"
              id={tabId(tab.id)}
              aria-selected={isShown}
              aria-controls={isShown ? panelId(tab.id) : undefined}
              tabIndex={index === tabStop ? 0 : -1}
              title={shortcut ? `${visibleText(tab.path)} (${shortcut})` : visibleText(tab.path)}
              onClick={() => onShow(tab.id)}
            >
              <span className="repo-tab-label">{name}</span>
            </button>
            <button
              type="button"
              className="repo-tab-close"
              tabIndex={-1}
              aria-label={`Close ${name}`}
              title={`Close ${name}`}
              onClick={() => onClose(tab.id)}
            >
              <CloseIcon size={12} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
