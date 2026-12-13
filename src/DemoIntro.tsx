import { useEffect, useRef, useState } from "react";
import { Button } from "./ui";

/** The welcome button's class: focus goes there when the phone note closes. */
const START_CLASS = "demo-start";

/**
 * The online demo's welcome screen (T220), in place of the desktop app's
 * "Compare two versions of a repository": the story behind its fake data
 * (src/backend/demo.ts) and the button that opens it.
 */
export function DemoWelcome({ id, onOpen }: { id?: string; onOpen: () => void }) {
  return (
    <div className="empty">
      <h1 className="empty-title">Review what a coding agent changed</h1>
      <p>
        A coding agent fixed the login of notes-app, a small sample app, in its own worktree: one
        commit and some uncommitted work. Open it to read every change before you merge.
      </p>
      <p>
        Look for the coloured dots next to some lines: each opens an example of Ask why, where your
        own Claude Code or Codex suggests, from the diff, the likely reason those lines changed.
      </p>
      <p>
        {/* The id: closing the last tab from the keyboard moves the focus here. */}
        <Button id={id} variant="primary" className={START_CLASS} onClick={onOpen}>
          Open the agent's worktree
        </Button>
      </p>
      <p className="muted">
        Everything here is made up: no git, no files of yours, and nothing leaves this page.
      </p>
    </div>
  );
}

/** Phone-sized screens, where the note covers the app. */
export const PHONE_SCREEN = "(max-width: 767px)";

/**
 * On a phone-sized screen, the online demo opens with this note over the
 * app instead of a phone layout (Elisa's choice, 7 Dec 2026): the app is a
 * desktop layout. A native modal dialog, so the app behind it can't take
 * the keyboard focus; it opens only while the screen is phone-sized, and
 * "Continue anyway" or Esc closes it for the visit.
 */
export function PhoneNote() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [dismissed, setDismissed] = useState(false);

  useEffect(() => {
    const note = dialog.current;
    if (!note || dismissed) return;
    const screen = window.matchMedia(PHONE_SCREEN);
    // Opens on a phone-sized screen, closes (not dismissed) on a wider one.
    const fit = () => {
      if (screen.matches && !note.open) note.showModal();
      else if (!screen.matches && note.open) note.close();
    };
    fit();
    screen.addEventListener("change", fit);
    return () => screen.removeEventListener("change", fit);
  }, [dismissed]);

  if (dismissed) return null;
  const dismiss = () => {
    dialog.current?.close();
    setDismissed(true);
    document.querySelector<HTMLElement>(`.${START_CLASS}`)?.focus();
  };
  return (
    <dialog
      ref={dialog}
      className="phone-note"
      aria-labelledby="phone-note-title"
      // Esc: the browser would close it; closed for the visit instead.
      onCancel={(event) => {
        event.preventDefault();
        dismiss();
      }}
    >
      <h1 id="phone-note-title" className="empty-title">
        Best on a computer
      </h1>
      <p>This demo is best on a computer: a diff's two sides need a wide screen.</p>
      <Button variant="primary" autoFocus onClick={dismiss}>
        Continue anyway
      </Button>
    </dialog>
  );
}
