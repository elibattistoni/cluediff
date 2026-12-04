import { type Chunk, getChunks, MergeView } from "@codemirror/merge";
import type { LanguageDescription } from "@codemirror/language";
import { Compartment, EditorState, type Extension, RangeSetBuilder } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  highlightSpecialChars,
  lineNumbers,
  ViewPlugin,
  type ViewUpdate,
} from "@codemirror/view";
import { useEffect, useMemo, useRef } from "react";
import type { ChangedFile, FileContents } from "./backend";
import {
  changedWordRanges,
  lineEndingNote,
  notShownReason,
  textOf,
  visibleText,
} from "./compare";
import { styleNonce } from "./cspNonce";
import { diffLanguages, syntaxColors } from "./syntax";
import { SideBadge } from "./ui";

const changedWord = Decoration.mark({ class: "wl-changedWord" });

/**
 * Marks the changed words of each chunk, in place of CodeMirror's
 * `highlightChanges` (which underlines them). Only chunks with lines on both
 * sides: in a block that was only added or only deleted, every word changed,
 * so the line tint alone says it and the text stays easy to read.
 */
function changedWordMarks(view: EditorView): DecorationSet {
  const info = getChunks(view.state);
  const builder = new RangeSetBuilder<Decoration>();
  if (!info) return builder.finish();
  for (const [from, to] of changedWordRanges(info.chunks, info.side === "a")) {
    builder.add(from, to, changedWord);
  }
  return builder.finish();
}

const changedWords = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    chunks: readonly Chunk[] | undefined;
    constructor(view: EditorView) {
      this.decorations = changedWordMarks(view);
      this.chunks = getChunks(view.state)?.chunks;
    }
    update(update: ViewUpdate) {
      const chunks = getChunks(update.state)?.chunks;
      if (chunks !== this.chunks) {
        this.chunks = chunks;
        this.decorations = changedWordMarks(update.view);
      }
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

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
    // Colours and sizes come from the design tokens (src/styles/tokens.css).
    "&": { backgroundColor: "var(--bg)", color: "var(--text)" },
    // The Night Lens focus ring, inside the editor; replaces CodeMirror's
    // 1 px dotted outline. Only where :has() is missing (WebKit before Safari
    // 15.4, macOS before 12.3): elsewhere App.css removes it for a line under
    // the focused side's header, since the editor is as tall as the file and
    // the window showed only part of the ring.
    "&.cm-focused": { outline: "2px solid var(--accent)", outlineOffset: "-2px" },
    ".cm-scroller": { font: "var(--text-code)" },
    ".cm-gutters": {
      backgroundColor: "var(--panel)",
      color: "var(--muted)",
      borderRight: "1px solid var(--border)",
    },
    ".cm-lineNumbers .cm-gutterElement": {
      font: "var(--text-line-number)",
      minWidth: "var(--line-number-width)",
      boxSizing: "border-box",
    },
    // A (old) on the left in red, B (new) on the right in green; whole changed
    // lines get a light tint, changed words a stronger one on top, with no
    // underline. Same specificity as CodeMirror's own merge rules (its
    // `&light` is one class, like this theme's `&`); these win because the
    // base theme is mounted first.
    "&.cm-merge-a .cm-changedLine": { backgroundColor: "var(--diff-deleted-line)" },
    "&.cm-merge-b .cm-changedLine": { backgroundColor: "var(--diff-added-line)" },
    "&.cm-merge-a .wl-changedWord": {
      backgroundColor: "var(--diff-deleted-word)",
      borderRadius: "var(--radius-mark)",
    },
    "&.cm-merge-b .wl-changedWord": {
      backgroundColor: "var(--diff-added-word)",
      borderRadius: "var(--radius-mark)",
    },
    // The empty side across from added or removed lines.
    ".cm-mergeSpacer": { backgroundColor: "var(--diff-filler)" },
    // Folded unchanged lines: a 30 px bar with centred grey text.
    "& .cm-collapsedLines": {
      background: "var(--panel)",
      color: "var(--muted)",
      font: "var(--text-label)",
      lineHeight: "20px",
      padding: "5px",
      textAlign: "center",
      "&:before, &:after": { content: "none" },
    },
    // The change marker next to the line numbers: − on a removed line (A),
    // + on an added line (B), so a change never shows by colour alone.
    // CodeMirror's change gutter holds one marker per changed line; the sign
    // is drawn on it, on the line's tint.
    ".cm-changeGutter": {
      width: "var(--change-marker-width)",
      padding: "0",
      font: "var(--text-line-number)",
      textAlign: "center",
    },
    "&.cm-merge-a .cm-changedLineGutter": {
      background: "var(--diff-deleted-line)",
      color: "var(--deleted-text)",
      "&::before": { content: '"\u2212"' },
    },
    "&.cm-merge-b .cm-changedLineGutter": {
      background: "var(--diff-added-line)",
      color: "var(--added-text)",
      "&::before": { content: '"+"' },
    },
  }),
  changedWords,
  syntaxColors,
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
 * Holds each side's language. Empty until its parser has loaded (a few ms,
 * once per language); the text shows meanwhile, uncoloured.
 */
const language = new Compartment();

/**
 * The compartment's content for plain text. One shared value, so comparing a
 * side's current language with it tells whether anything needs to change.
 */
const NO_LANGUAGE: Extension = [];

/** A side's language now: its parser if loaded, else plain text until it is. */
function languageNow(description: LanguageDescription | null): Extension {
  return description?.support ?? NO_LANGUAGE;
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
  /** What A and B are (branch or worktree names), shown in the headers. */
  sideNames: { a: string | undefined; b: string | undefined };
  contents: FileContents;
  /** Wrap long lines instead of scrolling sideways. */
  wrap: boolean;
}

/** Side-by-side diff of one file: A on the left, B on the right. */
export function DiffView({ file, contents, sideNames, wrap }: Props) {
  const oldReason = notShownReason(contents.old);
  const newReason = notShownReason(contents.new);
  const oldPath = file.oldPath ?? file.path;

  return (
    <div className="diff">
      <div className="diff-headers">
        <SideHeader
          label="A"
          name={sideNames.a}
          path={oldPath}
          missing={contents.old.kind === "missing"}
        />
        <SideHeader
          label="B"
          name={sideNames.b}
          path={file.path}
          missing={contents.new.kind === "missing"}
        />
      </div>
      {oldReason || newReason ? (
        <p className="notice">
          Not shown as text. A: {oldReason ?? describe(contents.old.kind)}. B:{" "}
          {newReason ?? describe(contents.new.kind)}.
        </p>
      ) : (
        <TextDiffWithNote
          oldText={textOf(contents.old)}
          newText={textOf(contents.new)}
          oldPath={oldPath}
          newPath={file.path}
          wrap={wrap}
        />
      )}
    </div>
  );
}

function describe(kind: "missing" | "text" | "binary" | "tooLarge"): string {
  return kind === "missing" ? "not in this side" : "text";
}

/** The side's badge and name, then the file's path in that side. */
function SideHeader({
  label,
  name,
  path,
  missing,
}: {
  label: "A" | "B";
  /** Already made visible (`SideOption.label`). */
  name: string | undefined;
  path: string;
  missing: boolean;
}) {
  return (
    <div
      className={`diff-header diff-header-${label.toLowerCase()}`}
      title={name ? `${label}: ${name}` : undefined}
    >
      <SideBadge side={label} />
      {name && <span className="diff-side-name">{name}</span>}
      <span className="path muted">{visibleText(path)}</span>
      {missing && <span className="muted"> (not in {label})</span>}
    </div>
  );
}

/** The text diff, with a note when line endings differ (the diff can't show them). */
interface TextDiffProps {
  oldText: string;
  newText: string;
  /** The file's path in A and in B (they differ after a rename): they pick the language. */
  oldPath: string;
  newPath: string;
  wrap: boolean;
}

function TextDiffWithNote(props: TextDiffProps) {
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
 * and the languages only reconfigure it, so the scroll position stays.
 */
function TextDiff({ oldText, newText, oldPath, newPath, wrap }: TextDiffProps) {
  const parent = useRef<HTMLDivElement>(null);
  const view = useRef<MergeView | null>(null);
  // Read when the view is built; later changes go through the effects below.
  const wrapNow = useRef(wrap);
  wrapNow.current = wrap;
  const languages = diffLanguages({ path: oldPath, text: oldText }, { path: newPath, text: newText });
  const languagesNow = useRef(languages);
  languagesNow.current = languages;

  useEffect(() => {
    if (!parent.current) return;
    // A parser loaded earlier colours the text from the start; otherwise the
    // effect below adds it once loaded.
    const extensions = (description: LanguageDescription | null) => [
      sideExtensions,
      colorScheme(),
      wrapping.of(wrapExtension(wrapNow.current)),
      language.of(languageNow(description)),
    ];
    const merge = new MergeView({
      a: { doc: oldText, extensions: extensions(languagesNow.current.a) },
      b: { doc: newText, extensions: extensions(languagesNow.current.b) },
      parent: parent.current,
      gutter: true,
      // Changed words are marked by `changedWords` instead (no underline).
      highlightChanges: false,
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

  // Gives each side its language. Runs after a rebuild too (the texts are
  // dependencies). A side whose language changed gets the new parser at once
  // if it is loaded, else plain text until it loads: never the parser of an
  // earlier path. A side that already has the right one is left alone.
  const { a: languageA, b: languageB } = languages;
  useEffect(() => {
    const merge = view.current;
    if (!merge) return;
    let current = true;
    const apply = (side: EditorView, support: Extension) => {
      if (current && language.get(side.state) !== support) {
        side.dispatch({ effects: language.reconfigure(support) });
      }
    };
    for (const [side, description] of [
      [merge.a, languageA],
      [merge.b, languageB],
    ] as const) {
      apply(side, languageNow(description));
      if (!description || description.support) continue;
      description.load().then(
        (support) => apply(side, support),
        // A parser that fails to load leaves the side uncoloured, still readable.
        (error: unknown) => console.warn(`no syntax colours for ${description.name}`, error),
      );
    }
    return () => {
      current = false;
    };
  }, [oldText, newText, languageA, languageB]);

  return <div className="merge" ref={parent} />;
}
