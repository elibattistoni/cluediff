/** What the button shows: a worktree with changes. */
export type Shown = { path: string; name: string; files: number }

declare module 'claude-code' {
  interface PluginState {
    'open-in-cluediff': {
      /** The worktree Claude last changed; null before the first change. */
      followed: string | null
      /** null: no changes, so no button. */
      shown: Shown | null
    }
  }
}
