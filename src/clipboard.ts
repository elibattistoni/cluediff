/**
 * Puts text on the system clipboard, from a click (CD-390). The page's own
 * Clipboard API first: no Tauri plugin or permission is needed. Where it is
 * missing or refuses, the older copy command on a hidden text field, then the
 * focus goes back where it was.
 */
export async function copyText(text: string): Promise<void> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return;
    }
  } catch {
    // Refused (e.g. no permission): try the copy command below.
  }
  const before = document.activeElement;
  const field = document.createElement("textarea");
  field.value = text;
  field.readOnly = true;
  field.className = "copy-buffer";
  field.setAttribute("aria-hidden", "true");
  document.body.append(field);
  field.select();
  let copied = false;
  try {
    copied = document.execCommand("copy");
  } finally {
    field.remove();
    if (before instanceof HTMLElement) before.focus();
  }
  if (!copied) throw new Error("the clipboard can't be reached");
}
