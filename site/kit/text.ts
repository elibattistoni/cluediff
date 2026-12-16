/*
 * Text to HTML for the working copy of the app. Everything goes through
 * `escape` first: the code and the answers are ours, but the question is what
 * the visitor types.
 */
import { MARK } from "./project";

const ENTITIES: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" };

export const escape = (text: string): string => text.replace(/[&<>"]/g, (c) => ENTITIES[c]);

/** A text with `code` between backticks; a blank line starts a paragraph. */
export function paragraphs(text: string): string {
  return text
    .split("\n\n")
    .map((part) => `<p>${escape(part).replace(/`([^`]+)`/g, "<code>$1</code>")}</p>`)
    .join("");
}

/** The colours of the made-up code: comment, string, keyword, type, function. */
const TOKEN =
  /(\/\/.*|\/\*.*)|("(?:[^"\\]|\\.)*")|\b(import|export|from|const|let|async|await|function|return|if|throw|new|type|for|of)\b|\b(Promise|Response|Note|Export|Error|AbortSignal|string|number|unknown)\b|([A-Za-z_$][\w$]*)(?=\()/g;
const CLASSES = ["comment", "string", "keyword", "type", "function"] as const;

const colored = (kind: (typeof CLASSES)[number], text: string) =>
  `<span class="kit-${kind}">${escape(text)}</span>`;

/** A line of code as HTML, with its colours and its changed words. */
export function code(line: string, path: string): string {
  let html = "";
  if (path.endsWith(".md")) {
    html = line.startsWith("#") ? colored("function", line) : escape(line);
  } else {
    let end = 0;
    for (const match of line.matchAll(TOKEN)) {
      const at = match.index ?? 0;
      const kind = CLASSES.find((_, i) => match[i + 1] !== undefined);
      html += escape(line.slice(end, at)) + (kind ? colored(kind, match[0]) : "");
      end = at + match[0].length;
    }
    html += escape(line.slice(end));
  }
  let open = false;
  return html.split(MARK).reduce((out, part) => {
    open = !open;
    return `${out}${open ? "<mark>" : "</mark>"}${part}`;
  });
}

/** A line as it is in the file, without the marks around changed words. */
export const plain = (line: string): string => line.split(MARK).join("");
