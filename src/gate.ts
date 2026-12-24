/**
 * Holds a repo tab's work back while the tab is hidden (CD-379): a request
 * already running when the tab is hidden finishes, but what would follow it
 * starts only once the tab is shown again. No React here: tested.
 */
export class Gate {
  private open = true;
  private waiting: (() => void)[] = [];

  /** Opens (the tab is shown) or closes (hidden). */
  set(open: boolean): void {
    this.open = open;
    if (!open) return;
    for (const resume of this.waiting.splice(0)) resume();
  }

  /** Resolves at once while open, else once opened again. */
  opened(): Promise<void> {
    return this.open ? Promise.resolve() : new Promise((resolve) => this.waiting.push(resolve));
  }
}
