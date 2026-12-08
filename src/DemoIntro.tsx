import { useState } from "react";
import { Button } from "./ui";

/**
 * The online demo's welcome screen (T220), in place of the desktop app's
 * "Compare two versions of a repository": the story behind its fake data
 * (src/backend/demo.ts) and the button that opens it.
 */
export function DemoWelcome({ onOpen }: { onOpen: () => void }) {
  return (
    <div className="empty">
      <h1 className="empty-title">Review what a coding agent changed</h1>
      <p>
        A coding agent fixed the login of notes-app, a small sample app, in its own worktree: one
        commit and some uncommitted work. Open it to read every change before you merge.
      </p>
      <p>
        <Button variant="primary" onClick={onOpen}>
          Open the agent's worktree
        </Button>
      </p>
      <p className="muted">
        Everything here is made up: no git, no files of yours, and nothing leaves this page.
      </p>
    </div>
  );
}

/**
 * On a phone-sized screen, the online demo opens with this note over the
 * app instead of a phone layout (Elisa's choice, 7 Dec 2026): the app is a
 * desktop layout. CSS shows it only below 768 px (App.css); "Continue
 * anyway" closes it for the visit.
 */
export function PhoneNote() {
  const [open, setOpen] = useState(true);
  if (!open) return null;
  return (
    <div className="phone-note" role="dialog" aria-modal="true" aria-labelledby="phone-note-title">
      <h1 id="phone-note-title" className="empty-title">
        Best on a computer
      </h1>
      <p>This demo is best on a computer: a diff's two sides need a wide screen.</p>
      <Button variant="primary" autoFocus onClick={() => setOpen(false)}>
        Continue anyway
      </Button>
    </div>
  );
}
