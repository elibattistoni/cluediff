import { type Chunk, getChunks, MergeView } from "@codemirror/merge";
import type { LanguageDescription } from "@codemirror/language";
import { Compartment, EditorState, type Extension, Facet, RangeSetBuilder } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  highlightSpecialChars,
  lineNumbers,
  ViewPlugin,
  type ViewUpdate,
} from "@codemirror/view";
import {
  type CSSProperties,
  lazy,
  type ReactNode,
  Suspense,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { type Asker, AskWhy } from "./AskWhy";
import type { ChangedFile, FileContent, FileContents } from "./backend";
import {
  changedWordRanges,
  lineEndingNote,
  notShownReason,
  startShare,
  textOf,
  visibleText,
} from "./compare";
import { styleNonce } from "./cspNonce";
import { type GroupMarks, lineFirstDiff } from "./lineDiff";
import { isMarkdown } from "./markdownFile";
import { readFocus, readTop, restoreAnchor, type ViewAnchor } from "./scrollAnchor";
import {
  diffLanguages,
  initialLanguage,
  setLanguage,
  switchLanguage,
  syntaxColors,
} from "./syntax";
import { Segmented, SideBadge, Splitter } from "./ui";
import { clampShare } from "./ui/splitterState";

// With the Markdown parser, so loaded only when a file is read formatted.
const MarkdownFile = /* @__PURE__ */ lazy(async () => ({ default: (await import("./MarkdownText")).MarkdownFile }));

const changedWord = Decoration.mark({ class: "wl-changedWord" });

/** What the view's diff says about its groups (see `lineFirstConfig`). */
const groupMarks = Facet.define<GroupMarks>();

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
  for (const [from, to] of changedWordRanges(info.chunks, info.side === "a", view.state.facet(groupMarks)[0])) {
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
 * Both sides are read-only but keep a real selection: "ask why" reads the
 * selected lines (see `AskWhy.tsx`).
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
    // The lines an open "ask why" card is about: an accent line at their
    // start, on top of the diff's tints (which stay).
    ".wl-askedLine": { boxShadow: "inset 3px 0 0 var(--accent)" },
  }),
  changedWords,
  syntaxColors,
];

/** CodeMirror's merge colors for a light or dark background. */
function colorScheme(): Extension {
  const dark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
  return EditorView.darkTheme.of(dark);
}

/**
 * Each editor view keeps its own wrap compartment in state, not one for the
 * file: a view answers only to the compartment it was built with, and a hot
 * reload (`npm run tauri dev`) runs the file again while the view stays
 * (CD-380).
 */
function wrapExtension(wrap: boolean): Extension {
  return wrap ? EditorView.lineWrapping : [];
}

/**
 * Lines first, then characters inside each changed group (see `lineDiff.ts`).
 * CodeMirror's own character diff fell back to one rough block for a file with
 * many separate changes; its limits still guard each group, so two very
 * different large single-line files don't freeze the window. `marks` is filled
 * in with each diff, for the changed words (`changedWordMarks`).
 */
function lineFirstConfig(marks: GroupMarks) {
  return { override: (a: string, b: string) => lineFirstDiff(a, b, marks) };
}

interface Props {
  file: ChangedFile;
  /** What A and B are (branch or worktree names), shown in the headers. */
  sideNames: { a: string | undefined; b: string | undefined };
  contents: FileContents;
  /** Wrap long lines instead of scrolling sideways. */
  wrap: boolean;
  /** Asks about this file's selected lines; without it, no "Ask why". */
  asker?: Asker;
}

/** The narrowest a side can be dragged to, in px: line numbers and some code. */
const MIN_SIDE = 160;

/** The same for a file with the Diff | Formatted switch: room for it in B's header. */
const MIN_SIDE_SWITCH = 200;

/**
 * Whether the file `key` is read formatted (CD-491): every file opens as its
 * diff, so its changes are never out of sight unasked; a Refresh of the same
 * file keeps the choice.
 */
function useFormatted(key: string, available: boolean): [boolean, (on: boolean) => void] {
  const [chosen, setChosen] = useState<string | null>(null);
  // Another file: forgotten, so coming back starts at the diff again.
  if (chosen !== null && chosen !== key) setChosen(null);
  return [available && chosen === key, (on) => setChosen(on ? key : null)];
}

/** The switch at the end of a Markdown file's header. `plain` names the other view. */
function FormattedSwitch({
  plain,
  formatted,
  onChange,
}: {
  plain: "Diff" | "Text";
  formatted: boolean;
  onChange: (formatted: boolean) => void;
}) {
  return (
    <Segmented
      label="Show the file as"
      options={[
        { key: "plain", label: plain },
        { key: "formatted", label: "Formatted", title: plain === "Diff" ? "Read all of B, formatted" : "Read the file formatted" },
      ]}
      value={formatted ? "formatted" : "plain"}
      onChange={(key) => onChange(key === "formatted")}
    />
  );
}

/** A Markdown file as a page to read (`MarkdownFile`); "Wrap lines" wraps its code. */
function FormattedFile({ text, wrap }: { text: string; wrap: boolean }) {
  return (
    // Gets the focus, so the keyboard can scroll it.
    <div className="markdown-file" tabIndex={0} role="region" aria-label="Formatted file">
      <div className={`markdown markdown-page${wrap ? " markdown-wrap" : ""}`}>
        <Suspense fallback={null}>
          <MarkdownFile text={text} />
        </Suspense>
      </div>
    </div>
  );
}

/** Side-by-side diff of one file: A on the left, B on the right. */
export function DiffView({ file, contents, sideNames, wrap, asker }: Props) {
  const oldReason = notShownReason(contents.old);
  const newReason = notShownReason(contents.new);
  const oldPath = file.oldPath ?? file.path;
  const textShown = !oldReason && !newReason;
  const oldMissing = contents.old.kind === "missing";
  const newMissing = contents.new.kind === "missing";

  // The divider between A and B: back to its start for every file (Elisa's
  // choice), so a share set by hand belongs to the file it was set on. Without
  // one (none yet, or reset), the start is worked out again at every width, so
  // the empty side of an added or deleted file stays at its narrowest.
  const fileKey = [sideNames.a, sideNames.b, oldPath, file.path].join("\0");
  // B can be read formatted, if there is one, whatever A is.
  const switchable = !newReason && !newMissing && isMarkdown(file.path);
  const [formatted, setFormatted] = useFormatted(fileKey, switchable);
  const [split, setSplit] = useState<{ file: string; share: number } | null>(null);
  // The width of the two sides together, without the scrollbar; 0 until measured.
  const [width, setWidth] = useState(0);
  const limits = { width, minPane: switchable ? MIN_SIDE_SWITCH : MIN_SIDE };
  const share = clampShare(
    split?.file === fileKey ? split.share : startShare(oldMissing, newMissing),
    limits,
  );
  const widthA = textShown && !formatted && width > 0 ? Math.round(share * width) : null;
  const paneA = useId();
  // The side without the file (an added or deleted one), shown empty.
  const empty = oldMissing && !newMissing ? "a" : newMissing && !oldMissing ? "b" : null;

  const style =
    widthA === null ? undefined : ({ "--diff-a-width": `${widthA}px` } as CSSProperties);
  const classes = ["diff"];
  if (widthA !== null) classes.push("diff-split");
  if (formatted) classes.push("diff-single");
  if (textShown && empty) classes.push(`diff-empty-${empty}`);

  return (
    <div className={classes.join(" ")} style={style}>
      <div className="diff-headers">
        {!formatted && <SideHeader label="A" name={sideNames.a} path={oldPath} missing={oldMissing} />}
        <SideHeader label="B" name={sideNames.b} path={file.path} missing={newMissing}>
          {switchable && <FormattedSwitch plain="Diff" formatted={formatted} onChange={setFormatted} />}
        </SideHeader>
      </div>
      {!textShown ? (
        <p className="notice" hidden={formatted}>
          Not shown as text. A: {oldReason ?? describe(contents.old.kind)}. B:{" "}
          {newReason ?? describe(contents.new.kind)}.
        </p>
      ) : (
        // Hidden, not removed, under the formatted file: the diff keeps its place.
        <div className="diff-body" hidden={formatted}>
          <TextDiffWithNote
            oldText={textOf(contents.old)}
            newText={textOf(contents.new)}
            oldPath={oldPath}
            newPath={file.path}
            wrap={wrap}
            paneA={paneA}
            onWidth={setWidth}
            asker={asker}
          >
            {width > 0 && (
              <Splitter
                share={share}
                limits={limits}
                onChange={(next) => setSplit({ file: fileKey, share: next })}
                onReset={() => setSplit(null)}
                label="Width of A and B"
                controls={paneA}
                valueText={(percent) => `A ${percent}%, B ${100 - percent}%`}
              />
            )}
          </TextDiffWithNote>
        </div>
      )}
      {formatted && <FormattedFile key={fileKey} text={textOf(contents.new)} wrap={wrap} />}
    </div>
  );
}

/**
 * One file the comparison didn't list as changed (the Files tab's "All"),
 * in one read-only pane (Elisa's choice): B's content, the same as A's, with
 * syntax colours and no diff colours.
 */
export function FileView({
  path,
  content,
  wrap,
}: {
  /** Its path in B, for display and to pick the language. */
  path: string;
  content: FileContent;
  wrap: boolean;
}) {
  const reason = notShownReason(content);
  const switchable = !reason && isMarkdown(path);
  const [formatted, setFormatted] = useFormatted(path, switchable);
  return (
    <div className="diff diff-single">
      <div className="diff-headers">
        <div className="diff-header" title={`${visibleText(path)}: unchanged, the same in A and B`}>
          <span className="path">{visibleText(path)}</span>
          <span className="diff-unchanged muted">Unchanged: same in A and B</span>
          {switchable && <FormattedSwitch plain="Text" formatted={formatted} onChange={setFormatted} />}
        </div>
      </div>
      {reason ? (
        <p className="notice">Not shown as text: {reason}.</p>
      ) : (
        <div className="diff-body" hidden={formatted}>
          <TextFile text={textOf(content)} path={path} wrap={wrap} />
        </div>
      )}
      {formatted && <FormattedFile key={path} text={textOf(content)} wrap={wrap} />}
    </div>
  );
}

/** One read-only CodeMirror editor: rebuilt when the text changes, like `TextDiff`. */
function TextFile({ text, path, wrap }: { text: string; path: string; wrap: boolean }) {
  const parent = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  // Holds line wrapping, so the toggle changes it without rebuilding the view.
  const [wrapping] = useState(() => new Compartment());
  const wrapNow = useRef(wrap);
  wrapNow.current = wrap;
  const language = diffLanguages({ path, text }, { path, text }).b;
  const languageNow = useRef(language);
  languageNow.current = language;

  useEffect(() => {
    if (!parent.current) return;
    const editor = new EditorView({
      doc: text,
      extensions: [
        sideExtensions,
        colorScheme(),
        wrapping.of(wrapExtension(wrapNow.current)),
        initialLanguage(languageNow.current),
      ],
      parent: parent.current,
    });
    view.current = editor;
    return () => {
      view.current = null;
      editor.destroy();
    };
  }, [text]);

  useEffect(() => {
    view.current?.dispatch({ effects: wrapping.reconfigure(wrapExtension(wrap)) });
  }, [wrap]);

  // The language's parser, once loaded (see `TextDiff`).
  useEffect(() => {
    const editor = view.current;
    if (!editor) return;
    let current = true;
    const { effect, load } = switchLanguage(editor.state, language);
    if (effect) editor.dispatch({ effects: effect });
    if (load) {
      load.load().then(
        (support) => {
          const loaded = current ? setLanguage(editor.state, support) : null;
          if (loaded) editor.dispatch({ effects: loaded });
        },
        (error: unknown) => console.warn(`no syntax colours for ${load.name}`, error),
      );
    }
    return () => {
      current = false;
    };
  }, [text, language]);

  return <div className="file-view" ref={parent} />;
}

function describe(kind: "missing" | "text" | "binary" | "tooLarge"): string {
  return kind === "missing" ? "not in this side" : "text";
}

/**
 * The side's badge and name, then the file's path in that side, or "no file"
 * when the side doesn't have it (the other header has the path). Short, as
 * that side opens at its narrowest; the tooltip says it in full.
 */
function SideHeader({
  label,
  name,
  path,
  missing,
  children,
}: {
  label: "A" | "B";
  /** Already made visible (`SideOption.label`). */
  name: string | undefined;
  path: string;
  missing: boolean;
  /** At the header's end: the Diff | Formatted switch. */
  children?: ReactNode;
}) {
  return (
    <div
      className={`diff-header diff-header-${label.toLowerCase()}${missing ? " diff-header-missing" : ""}${children ? " diff-header-switch" : ""}`}
      title={
        missing
          ? `${label}${name ? `: ${name}` : ""}, the file is not in this side`
          : name
            ? `${label}: ${name}`
            : undefined
      }
    >
      <SideBadge side={label} />
      {name && <span className="diff-side-name">{name}</span>}
      {missing ? (
        <span className="diff-no-file muted">no file</span>
      ) : (
        <span className="path muted">{visibleText(path)}</span>
      )}
      {children}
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
  /** The id A's editor gets (the divider controls it). */
  paneA: string;
  /** Told the width of the two sides together (without the scrollbar) when it changes. */
  onWidth: (width: number) => void;
  /** Asks about the selected lines (see `AskWhy`). */
  asker?: Asker;
  /** Placed over the two sides: the divider. */
  children?: ReactNode;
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
 * and the languages only reconfigure it, so the scroll position stays. A
 * rebuild of the same file (a Refresh that found it changed) shows the same
 * lines again and gives the focus back (`scrollAnchor.ts`).
 */
function TextDiff({
  oldText,
  newText,
  oldPath,
  newPath,
  wrap,
  paneA,
  onWidth,
  asker,
  children,
}: TextDiffProps) {
  const parent = useRef<HTMLDivElement>(null);
  const view = useRef<MergeView | null>(null);
  /** The view as state too, numbered: "ask why" starts again with each new one. */
  const [built, setBuilt] = useState<{ merge: MergeView; scroller: HTMLElement; n: number } | null>(
    null,
  );
  const builds = useRef(0);
  /** Where the last view was, read as it was destroyed. */
  const anchor = useRef<ViewAnchor | null>(null);
  const paths = `${oldPath}\0${newPath}`;
  // Holds line wrapping, so the toggle changes it without rebuilding the view.
  const [wrapping] = useState(() => new Compartment());
  // Read when the view is built; later changes go through the effects below.
  const wrapNow = useRef(wrap);
  wrapNow.current = wrap;
  const languages = diffLanguages({ path: oldPath, text: oldText }, { path: newPath, text: newText });
  const languagesNow = useRef(languages);
  languagesNow.current = languages;

  useEffect(() => {
    if (!parent.current) return;
    const scroller = parent.current;
    // The line at the top, as the user sees it (see `readTop`). Read again
    // after every scroll of the view (browsers send at most one a frame), and
    // in the next frame after the layout changed without one (Wrap lines, the
    // divider, the window's size): once for both sides, and outside either
    // editor's update, since reading one side can make the merge view update
    // the other.
    let top: ViewAnchor["top"] = null;
    let read: () => void = () => {};
    let relayout = 0;
    const relaid = EditorView.updateListener.of((update) => {
      if (!update.geometryChanged || relayout) return;
      relayout = requestAnimationFrame(() => {
        relayout = 0;
        read();
      });
    });
    // A parser loaded earlier colours the text from the start; otherwise the
    // effect below adds it once loaded.
    const marks: GroupMarks = { whole: [], words: [] };
    const extensions = (description: LanguageDescription | null) => [
      sideExtensions,
      groupMarks.of(marks),
      colorScheme(),
      wrapping.of(wrapExtension(wrapNow.current)),
      initialLanguage(description),
      relaid,
    ];
    const merge = new MergeView({
      a: { doc: oldText, extensions: extensions(languagesNow.current.a) },
      b: { doc: newText, extensions: extensions(languagesNow.current.b) },
      parent: parent.current,
      gutter: true,
      // Changed words are marked by `changedWords` instead (no underline).
      highlightChanges: false,
      collapseUnchanged: { margin: 3, minSize: 6 },
      diffConfig: lineFirstConfig(marks),
    });
    merge.a.dom.id = paneA;
    view.current = merge;
    builds.current += 1;
    setBuilt({ merge, scroller, n: builds.current });
    const texts = { a: oldText, b: newText };
    const kept = anchor.current;
    anchor.current = null;
    const cancel =
      kept?.paths === paths ? restoreAnchor(merge, kept, texts) : () => {};
    read = () => {
      top = readTop(merge);
    };
    // Scroll events are caught on the way down to the element that scrolls:
    // only its own, not the editors' sideways scrolling.
    const onScroll = (event: Event) => {
      if (event.target === scroller || event.target === merge.dom) read();
    };
    scroller.addEventListener("scroll", onScroll, { capture: true, passive: true });
    return () => {
      cancel();
      cancelAnimationFrame(relayout);
      read = () => {};
      scroller.removeEventListener("scroll", onScroll, { capture: true });
      anchor.current = { paths, texts, top, focus: readFocus(merge) };
      view.current = null;
      setBuilt(null);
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
    for (const [side, description] of [
      [merge.a, languageA],
      [merge.b, languageB],
    ] as const) {
      const { effect, load } = switchLanguage(side.state, description);
      if (effect) side.dispatch({ effects: effect });
      if (!load) continue;
      load.load().then(
        (support) => {
          // Not after the file changed: the side's language is decided again.
          const loaded = current ? setLanguage(side.state, support) : null;
          if (loaded) side.dispatch({ effects: loaded });
        },
        // A parser that fails to load leaves the side uncoloured, still readable.
        (error: unknown) => console.warn(`no syntax colours for ${load.name}`, error),
      );
    }
    return () => {
      current = false;
    };
  }, [oldText, newText, languageA, languageB]);

  // The sides' width, for the divider: measured before the first paint (no
  // 50/50 flash for an added file), then on every resize, including the
  // vertical scrollbar coming and going.
  useLayoutEffect(() => {
    const element = parent.current;
    if (!element) return;
    onWidth(element.clientWidth);
    const observer = new ResizeObserver(() => onWidth(element.clientWidth));
    observer.observe(element);
    return () => observer.disconnect();
  }, [onWidth]);

  return (
    <div className="merge-area">
      <div className="merge" ref={parent} />
      {children}
      {asker && built && (
        <AskWhy
          key={`${built.n}\0${paths}`}
          merge={built.merge}
          scroller={built.scroller}
          asker={asker}
        />
      )}
    </div>
  );
}
