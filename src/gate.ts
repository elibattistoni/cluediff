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

  /**
   * Calls `work` at once while open, else once opened again. At once means in
   * this very call: a tab hidden right after can't come between.
   */
  when(work: () => void): void {
    if (this.open) work();
    else this.waiting.push(work);
  }

  /** `request`'s answer, asked for as `when` says. */
  run<T>(request: () => Promise<T>): Promise<T> {
    return new Promise((resolve, reject) => this.when(() => request().then(resolve, reject)));
  }
}
