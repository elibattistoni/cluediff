import { type KeyboardEvent, type ReactNode, useId, useRef } from "react";
import { classes } from "./Button";
import { nextIndex, tabStopIndex } from "./keyboard";

export interface Tab {
  /** Stable and unique within the tabs. */
  id: string;
  label: ReactNode;
  /** What the tab shows when it is selected. */
  content: ReactNode;
}

interface TabsProps {
  /** The tabs' name for screen readers. */
  label: string;
  tabs: readonly Tab[];
  selectedId: string;
  onSelect: (id: string) => void;
}

/**
 * A row of tabs and the selected tab's content. One Tab stop on the row:
 * Left/Right, Home and End move between tabs and show them at once; Tab then
 * goes into the content.
 */
export function Tabs({ label, tabs, selectedId, onSelect }: TabsProps) {
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const idBase = useId();
  const selected = tabs.findIndex((tab) => tab.id === selectedId);
  const tabStop = tabStopIndex(selected, tabs.length);
  const current = tabs[tabStop];

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const focused = buttons.current.indexOf(event.target as HTMLButtonElement);
    const to = nextIndex(event.key, focused, tabs.length, "horizontal");
    if (to === null) return;
    event.preventDefault();
    onSelect(tabs[to].id);
    buttons.current[to]?.focus();
  };

  return (
    <div className="tabs">
      <div className="tab-list" role="tablist" aria-label={label} onKeyDown={onKeyDown}>
        {tabs.map((tab, index) => (
          <button
            key={tab.id}
            ref={(el) => {
              buttons.current[index] = el;
            }}
            type="button"
            role="tab"
            id={`${idBase}-tab-${index}`}
            aria-selected={index === tabStop}
            aria-controls={`${idBase}-panel`}
            tabIndex={index === tabStop ? 0 : -1}
            className={classes("tab", index === tabStop && "selected")}
            onClick={() => onSelect(tab.id)}
          >
            {tab.label}
          </button>
        ))}
      </div>
      {current && (
        <div
          className="tab-panel"
          role="tabpanel"
          id={`${idBase}-panel`}
          aria-labelledby={`${idBase}-tab-${tabStop}`}
          tabIndex={0}
        >
          {current.content}
        </div>
      )}
    </div>
  );
}
