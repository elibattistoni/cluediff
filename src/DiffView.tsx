import { MergeView } from "@codemirror/merge";
import { EditorState, type Extension } from "@codemirror/state";
import { EditorView, highlightSpecialChars, lineNumbers } from "@codemirror/view";
import { useEffect, useRef } from "react";
import type { ChangedFile, FileContents } from "./backend";
import { notShownReason, textOf } from "./compare";
import { styleNonce } from "./cspNonce";

/**
 * Both sides are read-only but keep a real selection, so a later version can
 * read the selected lines ("ask why").
 */
const sideExtensions: Extension = [
  lineNumbers(),
  highlightSpecialChars(),
  EditorState.readOnly.of(true),
  EditorView.cspNonce.of(styleNonce() ?? ""),
  EditorView.theme({
    "&": { backgroundColor: "var(--bg)", color: "var(--fg)" },
    ".cm-scroller": { fontFamily: "var(--mono)", fontSize: "12.5px", lineHeight: "1.5" },
    ".cm-gutters": {
      backgroundColor: "var(--bg-soft)",
      color: "var(--muted)",
      borderRight: "1px solid var(--border)",
    },
  }),
];

/** CodeMirror's merge colors for a light or dark background. */
function colorScheme(): Extension {
  const dark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
  return EditorView.darkTheme.of(dark);
}

/** Stop the detailed diff after this long and fall back to a rougher one. */
const DIFF_TIMEOUT_MS = 2000;

interface Props {
  file: ChangedFile;
  contents: FileContents;
}

/** Side-by-side diff of one file: A on the left, B on the right. */
export function DiffView({ file, contents }: Props) {
  const oldReason = notShownReason(contents.old);
  const newReason = notShownReason(contents.new);
  const oldPath = file.oldPath ?? file.path;

  return (
    <div className="diff">
      <div className="diff-headers">
        <SideHeader label="A" path={oldPath} missing={contents.old.kind === "missing"} />
        <SideHeader label="B" path={file.path} missing={contents.new.kind === "missing"} />
      </div>
      {oldReason || newReason ? (
        <p className="notice">
          Not shown as text. A: {oldReason ?? describe(contents.old.kind)}. B:{" "}
          {newReason ?? describe(contents.new.kind)}.
        </p>
      ) : (
        <TextDiff oldText={textOf(contents.old)} newText={textOf(contents.new)} />
      )}
    </div>
  );
}

function describe(kind: "missing" | "text" | "binary" | "tooLarge"): string {
  return kind === "missing" ? "not in this side" : "text";
}

function SideHeader({ label, path, missing }: { label: string; path: string; missing: boolean }) {
  return (
    <div className="diff-header">
      <span className="side-badge">{label}</span>
      <span className="path">{path}</span>
      {missing && <span className="muted"> (not in {label})</span>}
    </div>
  );
}

/** The CodeMirror merge view; rebuilt whenever the texts change. */
function TextDiff({ oldText, newText }: { oldText: string; newText: string }) {
  const parent = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!parent.current) return;
    const view = new MergeView({
      a: { doc: oldText, extensions: [sideExtensions, colorScheme()] },
      b: { doc: newText, extensions: [sideExtensions, colorScheme()] },
      parent: parent.current,
      gutter: true,
      highlightChanges: true,
      collapseUnchanged: { margin: 3, minSize: 6 },
      diffConfig: { timeout: DIFF_TIMEOUT_MS },
    });
    return () => view.destroy();
  }, [oldText, newText]);

  return <div className="merge" ref={parent} />;
}
