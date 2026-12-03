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
 * Left/Right (wrapping at the ends), Home and End move between tabs and show
 * them at once; Tab then goes into the content. Each tab has its own panel;
 * only the selected one is shown and rendered.
 */
export function Tabs({ label, tabs, selectedId, onSelect }: TabsProps) {
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const idBase = useId();
  const selected = tabs.findIndex((tab) => tab.id === selectedId);
  const tabStop = tabStopIndex(selected, tabs.length);
  // Ids from the tab's position: React's useId is unique per component, and
  // positions are stable while the tabs are.
  const tabId = (index: number) => `${idBase}-tab-${index}`;
  const panelId = (index: number) => `${idBase}-panel-${index}`;

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const focused = buttons.current.indexOf(event.target as HTMLButtonElement);
    const to = nextIndex(event.key, focused, tabs.length, "horizontal", true);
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
            id={tabId(index)}
            aria-selected={index === tabStop}
            aria-controls={panelId(index)}
            tabIndex={index === tabStop ? 0 : -1}
            className={classes("tab", index === tabStop && "selected")}
            onClick={() => onSelect(tab.id)}
          >
            {tab.label}
          </button>
        ))}
      </div>
      {tabs.map((tab, index) => (
        <div
          key={tab.id}
          className="tab-panel"
          role="tabpanel"
          id={panelId(index)}
          aria-labelledby={tabId(index)}
          tabIndex={0}
          hidden={index !== tabStop}
        >
          {index === tabStop && tab.content}
        </div>
      ))}
    </div>
  );
}
