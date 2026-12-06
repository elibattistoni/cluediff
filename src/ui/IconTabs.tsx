import { type KeyboardEvent, type ReactNode, useRef } from "react";
import { classes } from "./Button";
import { nextIndex, tabStopIndex } from "./keyboard";

/** One tab of an icon column. */
export interface IconTab {
  /** Stable and unique within the column. */
  id: string;
  icon: ReactNode;
  /** The tab's name: read by screen readers and shown as its tooltip. */
  name: string;
  /** Shown, but can't be picked; `disabledNote` says why, after the name. */
  disabled?: boolean;
  disabledNote?: string;
}

interface IconTabsProps {
  /** The column's name for screen readers (e.g. "Views"). */
  label: string;
  tabs: readonly IconTab[];
  selectedId: string;
  onSelect: (id: string) => void;
  /** The id of the panel the tabs switch (`aria-controls`). */
  controls: string;
  /** Prefix of the tabs' ids: the panel is labelled by `iconTabId(idPrefix, selectedId)`. */
  idPrefix: string;
}

/** The id of one tab of an `IconTabs`, for the panel's `aria-labelledby`. */
export function iconTabId(idPrefix: string, id: string): string {
  return `${idPrefix}-tab-${id}`;
}

/**
 * A vertical column of icon-only tabs (the left edge's Files, History, PRs):
 * a WAI-ARIA tab list that switches one panel shown elsewhere. One Tab stop,
 * on the selected tab: Up/Down (wrapping at the ends), Home and End move and
 * show the tab at once. A disabled tab still gets the focus, so screen
 * readers find it, but is never selected. The name shows as a tooltip.
 */
export function IconTabs({ label, tabs, selectedId, onSelect, controls, idPrefix }: IconTabsProps) {
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const selected = tabs.findIndex((tab) => tab.id === selectedId && !tab.disabled);
  const tabStop = tabStopIndex(selected, tabs.length);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const focused = buttons.current.indexOf(event.target as HTMLButtonElement);
    const to = nextIndex(event.key, focused, tabs.length, "vertical", true);
    if (to === null) return;
    event.preventDefault();
    if (!tabs[to].disabled) onSelect(tabs[to].id);
    buttons.current[to]?.focus();
  };

  return (
    <div
      className="icon-tabs"
      role="tablist"
      aria-label={label}
      aria-orientation="vertical"
      onKeyDown={onKeyDown}
    >
      {tabs.map((tab, index) => {
        const isSelected = index === selected;
        const name = tab.disabled && tab.disabledNote ? `${tab.name} (${tab.disabledNote})` : tab.name;
        return (
          <button
            key={tab.id}
            ref={(el) => {
              buttons.current[index] = el;
            }}
            type="button"
            role="tab"
            id={iconTabId(idPrefix, tab.id)}
            aria-label={name}
            title={name}
            aria-selected={isSelected}
            aria-disabled={tab.disabled || undefined}
            // A disabled tab has no panel yet (Codex review of PR #50).
            aria-controls={tab.disabled ? undefined : controls}
            tabIndex={index === tabStop ? 0 : -1}
            className={classes("icon-tab", isSelected && "selected")}
            onClick={() => !tab.disabled && onSelect(tab.id)}
          >
            {tab.icon}
          </button>
        );
      })}
    </div>
  );
}
