import type { ReactNode } from "react";

/**
 * The 52 px bar at the top of the window: `panel` background, a hairline
 * below, 10 px between items. Put a `<ToolbarSpacer />` between the items on
 * the left and those on the right.
 *
 * A plain `<header>`, not an ARIA "toolbar": each control keeps its own Tab
 * stop, which suits a handful of different controls (pickers, buttons).
 */
export function Toolbar({ children, label }: { children: ReactNode; label?: string }) {
  return (
    <header className="toolbar" aria-label={label}>
      {children}
    </header>
  );
}

/** Pushes the items after it to the right end of the toolbar. */
export function ToolbarSpacer() {
  return <span className="toolbar-spacer" />;
}
