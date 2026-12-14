/**
 * The user guide on the website (CD-414). The app links to these sections
 * ("Learn more"); Help → ClueDiff Guide opens the guide's start. They are the
 * table "Links from the app" in `docs/guide/README.md`, and the Rust ones in
 * `src-tauri/src/guide.rs`: an anchor never changes, because installed apps
 * link to it.
 */
export const GUIDE_ADDRESS = "https://cluediff.com/guide/";

/** A section the app links to, as its anchor on the guide page. */
export type GuideSection = "terminal-command" | "claude-code" | "codex" | "what-ask-why-sends";

export const GUIDE_SECTIONS: readonly GuideSection[] = [
  "terminal-command",
  "claude-code",
  "codex",
  "what-ask-why-sends",
];

/** The guide's address at `section`. */
export function guideAddress(section: GuideSection): string {
  return `${GUIDE_ADDRESS}#${section}`;
}
