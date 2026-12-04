import {
  defineLanguageFacet,
  HighlightStyle,
  Language,
  LanguageDescription,
  languageDataProp,
  LanguageSupport,
  LRLanguage,
  syntaxHighlighting,
} from "@codemirror/language";
import { styleTags, tags as t } from "@lezer/highlight";
import { Compartment, type EditorState, type Extension, type StateEffect } from "@codemirror/state";

/**
 * Syntax colours of the diff: the five `--syntax-*` tokens of the design
 * system (docs/design.md, "Syntax"); everything else keeps the text colour.
 * Each one reaches 4.5 : 1 on the background and on all four diff tints.
 */
const KEYWORD = "var(--syntax-keyword)";
const STRING = "var(--syntax-string)";
const FUNCTION = "var(--syntax-function)";
const TYPE = "var(--syntax-type)";
const COMMENT = "var(--syntax-comment)";

/**
 * Which parser tags get which colour. A rule also covers the more specific
 * tags under it: `t.keyword` covers control and definition keywords,
 * `t.comment` line, block and doc comments, `t.function(t.variableName)` the
 * name in a function definition.
 */
export const highlightStyle = HighlightStyle.define([
  { tag: [t.keyword, t.bool, t.null, t.self], color: KEYWORD },
  { tag: [t.string, t.regexp, t.character], color: STRING },
  { tag: [t.function(t.variableName), t.function(t.propertyName), t.macroName], color: FUNCTION },
  { tag: [t.typeName, t.className, t.tagName], color: TYPE },
  { tag: t.comment, color: COMMENT },
  // Markdown: headings like keywords, links like functions, inline code like
  // strings, and the marks (#, *, >, backticks) as quiet as comments.
  { tag: t.heading, color: KEYWORD, fontWeight: "600" },
  { tag: [t.link, t.url], color: FUNCTION },
  { tag: t.monospace, color: STRING },
  { tag: [t.processingInstruction, t.contentSeparator], color: COMMENT },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strong, fontWeight: "600" },
  { tag: t.strikethrough, textDecoration: "line-through" },
]);

/** The colours, for every side of the diff; without a language they change nothing. */
export const syntaxColors: Extension = syntaxHighlighting(highlightStyle);

/** A language from a Lezer LR parser; its grammar already says which node is which tag. */
function lrLanguage(name: string, parser: LRLanguage["parser"]): LanguageSupport {
  return new LanguageSupport(LRLanguage.define({ name, parser }));
}

/**
 * Where the grammars' own tags differ from docs/design.md. JavaScript and
 * TypeScript: a class method's name is a function (the grammar tags it like a
 * class field). Object-literal methods stay plain: their name node is shared
 * with plain object keys.
 */
const javascriptTags = styleTags({
  "MethodDeclaration/PropertyDefinition": t.function(t.definition(t.propertyName)),
});

/** CSS: `calc()` and `rgb()` are functions, not keywords; units (`px`, `%`) keep the text colour like their number. */
const cssTags = styleTags({ Callee: t.function(t.variableName), Unit: [] });

/** The JavaScript parser in a dialect ("ts", "jsx", "ts jsx" or none), with `javascriptTags`. */
async function javascript(name: string, dialect: string): Promise<LanguageSupport> {
  const { parser } = await import("@lezer/javascript");
  return lrLanguage(name, parser.configure({ dialect, props: [javascriptTags] }));
}

/**
 * The languages the diff can colour. Each parser is its own chunk of the
 * build, loaded the first time a file needs it (from the app's own files, as
 * the CSP's `default-src 'self'` asks).
 */
export const LANGUAGES: readonly LanguageDescription[] = [
  LanguageDescription.of({
    name: "TypeScript",
    extensions: ["ts", "mts", "cts"],
    load: () => javascript("typescript", "ts"),
  }),
  LanguageDescription.of({
    name: "TSX",
    extensions: ["tsx"],
    load: () => javascript("tsx", "ts jsx"),
  }),
  LanguageDescription.of({
    name: "JavaScript",
    extensions: ["js", "mjs", "cjs"],
    load: () => javascript("javascript", ""),
  }),
  LanguageDescription.of({
    name: "JSX",
    extensions: ["jsx"],
    load: () => javascript("jsx", "jsx"),
  }),
  LanguageDescription.of({
    name: "Rust",
    extensions: ["rs"],
    load: async () => lrLanguage("rust", (await import("@lezer/rust")).parser),
  }),
  LanguageDescription.of({
    name: "Python",
    extensions: ["py", "pyi"],
    load: async () => lrLanguage("python", (await import("@lezer/python")).parser),
  }),
  LanguageDescription.of({
    name: "JSON",
    extensions: ["json"],
    load: async () => lrLanguage("json", (await import("@lezer/json")).parser),
  }),
  LanguageDescription.of({
    name: "CSS",
    extensions: ["css"],
    load: async () =>
      lrLanguage("css", (await import("@lezer/css")).parser.configure({ props: [cssTags] })),
  }),
  LanguageDescription.of({
    name: "Markdown",
    extensions: ["md", "markdown"],
    load: async () => {
      // Not an LR parser: wrapped by hand, as @codemirror/lang-markdown does.
      // The language's data is on the document node too: without nested
      // parsers CodeMirror doesn't need it, but once code blocks get their own
      // parsers it is how Markdown stays the active language around them. The
      // text of code blocks has no tag (the grammar tags it like inline code):
      // it stays plain text.
      const { parser, GFM } = await import("@lezer/markdown");
      const data = defineLanguageFacet();
      const configured = parser.configure([
        GFM,
        { props: [styleTags({ CodeText: [] }), languageDataProp.add({ Document: data })] },
      ]);
      return new LanguageSupport(new Language(data, configured, [], "markdown"));
    },
  }),
];

/** The language of a file, by its name's extension (any case); `null` for plain text. */
export function languageOf(path: string): LanguageDescription | null {
  const name = path.slice(path.lastIndexOf("/") + 1).toLowerCase();
  return LanguageDescription.matchFilename(LANGUAGES, name);
}

/**
 * Largest side, in characters, that still gets colours. A parser reads a file
 * from its start, so colouring a change deep in a large file means parsing
 * everything before it, in steps of up to 100 ms that delay clicks and
 * scrolling. Measured in the browser demo: a 0.48 MB file, changed in the
 * middle, took 265 ms of parsing (colours after 0.5 s); a 2.5 MB file took
 * 1.4 s (colours after 1.8 s). Without colours, neither had any step over
 * 50 ms.
 */
export const SYNTAX_SIZE_LIMIT = 512 * 1024;

/** Whether a diff gets colours: only when both sides are within the limit, so they look alike. */
export function withinSyntaxLimit(oldText: string, newText: string): boolean {
  return oldText.length <= SYNTAX_SIZE_LIMIT && newText.length <= SYNTAX_SIZE_LIMIT;
}

/** One side of a diff, as far as its colours go. */
export interface SideText {
  path: string;
  text: string;
}

/**
 * The language of each side: by its own path (they differ after a rename),
 * and none for either side when the diff is over the size limit, even if the
 * parser is already loaded.
 */
export function diffLanguages(
  a: SideText,
  b: SideText,
): { a: LanguageDescription | null; b: LanguageDescription | null } {
  if (!withinSyntaxLimit(a.text, b.text)) return { a: null, b: null };
  return { a: languageOf(a.path), b: languageOf(b.path) };
}

/**
 * Holds each side's language in the diff view. Empty until its parser has
 * loaded (a few ms, once per language); the text shows meanwhile, uncoloured.
 */
const languageCompartment = new Compartment();

/**
 * The compartment's content for plain text. One shared value, so comparing a
 * side's current language with it tells whether anything needs to change.
 */
const NO_LANGUAGE: Extension = [];

/** A side's language now: its parser if loaded, else plain text until it is. */
function languageNow(description: LanguageDescription | null): Extension {
  return description?.support ?? NO_LANGUAGE;
}

/** A side's language when its view is built: the parser if already loaded, else plain text. */
export function initialLanguage(description: LanguageDescription | null): Extension {
  return languageCompartment.of(languageNow(description));
}

/**
 * Gives a side `support` (a loaded parser, or plain text): the effect to
 * dispatch, or `null` when the side already has it.
 */
export function setLanguage(state: EditorState, support: Extension): StateEffect<unknown> | null {
  return languageCompartment.get(state) === support ? null : languageCompartment.reconfigure(support);
}

/**
 * What a side does when its file's language may have changed. `effect`: the
 * new parser at once if loaded, else plain text, never the parser of an
 * earlier path; `null` when the side already has the right one. `load`: the
 * parser to load and then give the side with `setLanguage`, if any.
 */
export function switchLanguage(
  state: EditorState,
  description: LanguageDescription | null,
): { effect: StateEffect<unknown> | null; load: LanguageDescription | null } {
  return {
    effect: setLanguage(state, languageNow(description)),
    load: description && !description.support ? description : null,
  };
}
