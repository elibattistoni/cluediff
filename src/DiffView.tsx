import { MergeView } from "@codemirror/merge";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { EditorView, highlightSpecialChars, lineNumbers } from "@codemirror/view";
import { useEffect, useMemo, useRef } from "react";
import type { ChangedFile, FileContents } from "./backend";
import { lineEndingNote, notShownReason, textOf, visibleText } from "./compare";
import { styleNonce } from "./cspNonce";

/**
 * Both sides are read-only but keep a real selection, so a later version can
 * read the selected lines ("ask why").
 */
const sideExtensions: Extension = [
  lineNumbers(),
  // Shown as markers too, on top of CodeMirror's own list: bidirectional
  // embeddings and an isolate (it already marks the overrides), invisible
  // operators, Hangul fillers, and the tag characters and supplementary
  // variation selectors used to hide text in plain sight. Emoji variation
  // selectors (U+FE00–FE0F) stay unmarked: they are common in ordinary text.
  highlightSpecialChars({
    addSpecialChars:
      /[\u202a-\u202c\u2068\u2060-\u2064\u115f\u1160\u3164\uffa0\u{e0000}-\u{e007f}\u{e0100}-\u{e01ef}]/u,
  }),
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

/** Holds line wrapping, so the toggle changes it without rebuilding the view. */
const wrapping = new Compartment();

function wrapExtension(wrap: boolean): Extension {
  return wrap ? EditorView.lineWrapping : [];
}

/**
 * Limits of the detailed diff, after which CodeMirror falls back to a rougher
 * but fast one. `scanLimit: 500` is CodeMirror's own default, which a custom
 * `diffConfig` replaces: without it, two very different large single-line
 * files (still under the 5 MiB preview limit) take seconds and freeze the
 * window.
 */
const DIFF_CONFIG = { scanLimit: 500, timeout: 2000 };

interface Props {
  file: ChangedFile;
  contents: FileContents;
  /** Wrap long lines instead of scrolling sideways. */
  wrap: boolean;
}

/** Side-by-side diff of one file: A on the left, B on the right. */
export function DiffView({ file, contents, wrap }: Props) {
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
        <TextDiffWithNote oldText={textOf(contents.old)} newText={textOf(contents.new)} wrap={wrap} />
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
      <span className="path">{visibleText(path)}</span>
      {missing && <span className="muted"> (not in {label})</span>}
    </div>
  );
}

/** The text diff, with a note when line endings differ (the diff can't show them). */
function TextDiffWithNote(props: { oldText: string; newText: string; wrap: boolean }) {
  // Scans up to two 5 MiB texts: only when they change, not on every render.
  const note = useMemo(
    () => lineEndingNote(props.oldText, props.newText),
    [props.oldText, props.newText],
  );
  return (
    <>
      {note && <p className="notice line-endings">{note}</p>}
      <TextDiff {...props} />
    </>
  );
}

/**
 * The CodeMirror merge view: rebuilt when the texts change; the wrap toggle
 * only reconfigures it, so the scroll position stays.
 */
function TextDiff({ oldText, newText, wrap }: { oldText: string; newText: string; wrap: boolean }) {
  const parent = useRef<HTMLDivElement>(null);
  const view = useRef<MergeView | null>(null);
  // Read when the view is built; later changes go through the effect below.
  const wrapNow = useRef(wrap);
  wrapNow.current = wrap;

  useEffect(() => {
    if (!parent.current) return;
    const extensions = () => [sideExtensions, colorScheme(), wrapping.of(wrapExtension(wrapNow.current))];
    const merge = new MergeView({
      a: { doc: oldText, extensions: extensions() },
      b: { doc: newText, extensions: extensions() },
      parent: parent.current,
      gutter: true,
      highlightChanges: true,
      collapseUnchanged: { margin: 3, minSize: 6 },
      diffConfig: DIFF_CONFIG,
    });
    view.current = merge;
    return () => {
      view.current = null;
      merge.destroy();
    };
  }, [oldText, newText]);

  useEffect(() => {
    const merge = view.current;
    if (!merge) return;
    const effects = wrapping.reconfigure(wrapExtension(wrap));
    merge.a.dispatch({ effects });
    merge.b.dispatch({ effects });
  }, [wrap]);

  return <div className="merge" ref={parent} />;
}
