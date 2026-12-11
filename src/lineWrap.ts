/**
 * Wrap lines, in the editors. In its own module, not in `DiffView.tsx`: an
 * editor only answers to the compartment it was built with. A hot reload
 * (`npm run tauri dev`) of the component's file made a new one while the
 * editors kept the old, and the toggle did nothing (CD-380).
 */
import { Compartment, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";

/** Holds line wrapping, so the toggle changes it without rebuilding the view. */
export const wrapping = new Compartment();

export function wrapExtension(wrap: boolean): Extension {
  return wrap ? EditorView.lineWrapping : [];
}
