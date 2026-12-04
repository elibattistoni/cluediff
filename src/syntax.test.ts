import {
  ensureSyntaxTree,
  language,
  LanguageDescription,
  LanguageSupport,
  LRLanguage,
} from "@codemirror/language";
import { EditorState, type StateEffect } from "@codemirror/state";
import { highlightTree } from "@lezer/highlight";
import { parser as jsonParser } from "@lezer/json";
import { parser as rustParser } from "@lezer/rust";
import { describe, expect, it } from "vitest";
import {
  diffLanguages,
  highlightStyle,
  initialLanguage,
  LANGUAGES,
  languageOf,
  setLanguage,
  SYNTAX_SIZE_LIMIT,
  switchLanguage,
  withinSyntaxLimit,
} from "./syntax";

describe("languageOf", () => {
  it.each([
    ["src/App.tsx", "TSX"],
    ["src/syntax.ts", "TypeScript"],
    ["vite.config.mts", "TypeScript"],
    ["scripts/build.mjs", "JavaScript"],
    ["src-tauri/src/main.rs", "Rust"],
    ["tools/check.py", "Python"],
    ["package.json", "JSON"],
    ["docs/design.md", "Markdown"],
    ["README.MD", "Markdown"],
    ["src/App.css", "CSS"],
  ])("%s is %s", (path, name) => {
    expect(languageOf(path)?.name).toBe(name);
  });

  it.each(["Makefile", "LICENSE", "logo.png", "notes.txt", "src.ts/readme"])(
    "%s stays plain text",
    (path) => {
      expect(languageOf(path)).toBeNull();
    },
  );

  it("looks only at the file name, not the folders", () => {
    expect(languageOf("docs.md/notes")).toBeNull();
  });
});

describe("withinSyntaxLimit", () => {
  const atLimit = "x".repeat(SYNTAX_SIZE_LIMIT);
  it("colours sides up to the limit", () => {
    expect(withinSyntaxLimit(atLimit, "")).toBe(true);
  });
  it("leaves both sides plain when either is over it", () => {
    expect(withinSyntaxLimit(`${atLimit}x`, "small")).toBe(false);
    expect(withinSyntaxLimit("small", `${atLimit}x`)).toBe(false);
  });
});

describe("diffLanguages", () => {
  it("picks each side's language by its own path, as after a rename", () => {
    const langs = diffLanguages({ path: "tools/stats.py", text: "x" }, { path: "src/stats.ts", text: "x" });
    expect(langs.a?.name).toBe("Python");
    expect(langs.b?.name).toBe("TypeScript");
  });

  it("leaves an oversized diff plain even when its parser is already loaded", async () => {
    const typescript = languageOf("a.ts");
    await typescript?.load();
    expect(typescript?.support).toBeDefined();
    const big = "x".repeat(SYNTAX_SIZE_LIMIT + 1);
    expect(diffLanguages({ path: "a.ts", text: big }, { path: "a.ts", text: "small" })).toEqual({
      a: null,
      b: null,
    });
  });
});

/** The colour a class of the highlight style gives, from its CSS rule. */
function colorOfClass(cls: string): string | undefined {
  const rules = highlightStyle.module?.getRules() ?? "";
  const rule = new RegExp(`\\.${cls}\\s*\\{([^}]*)\\}`).exec(rules);
  return /color:\s*var\(--syntax-(\w+)\)/.exec(rule?.[1] ?? "")?.[1];
}

/** Every highlighted piece of `code`, as `text → token` (only the coloured ones). */
async function colours(languageName: string, code: string): Promise<Map<string, string>> {
  const description = LANGUAGES.find((d) => d.name === languageName);
  if (!description) throw new Error(`no ${languageName}`);
  const support = await description.load();
  const tree = support.language.parser.parse(code);
  const found = new Map<string, string>();
  highlightTree(tree, highlightStyle, (from, to, classes) => {
    for (const cls of classes.split(" ")) {
      const color = colorOfClass(cls);
      if (color) found.set(code.slice(from, to), color);
    }
  });
  return found;
}

describe("syntax colours", () => {
  it("colours TypeScript", async () => {
    const found = await colours(
      "TypeScript",
      '// greet\ninterface User { name: string }\nexport function greet(u: User) {\n  return format("hi", u.name);\n}\n',
    );
    expect(found.get("// greet")).toBe("comment");
    expect(found.get("interface")).toBe("keyword");
    expect(found.get("User")).toBe("type");
    expect(found.get("greet")).toBe("function");
    expect(found.get("format")).toBe("function");
    expect(found.get('"hi"')).toBe("string");
    expect(found.get("return")).toBe("keyword");
  });

  it("colours TSX tags", async () => {
    const found = await colours("TSX", 'const x = <div className="a">{y}</div>;\n');
    expect(found.get("div")).toBe("type");
    expect(found.get('"a"')).toBe("string");
  });

  it("colours Rust", async () => {
    const found = await colours(
      "Rust",
      '/// Doc\nfn main() {\n    let s: String = String::new();\n    println!("{}", s);\n}\n',
    );
    expect(found.get("/// Doc")).toBe("comment");
    expect(found.get("fn")).toBe("keyword");
    expect(found.get("main")).toBe("function");
    expect(found.get("String")).toBe("type");
    // The macro's name and its "!" are two pieces, both coloured.
    expect(found.get("println")).toBe("function");
    expect(found.get("!")).toBe("function");
    expect(found.get('"{}"')).toBe("string");
  });

  it("colours Python", async () => {
    const found = await colours(
      "Python",
      '# note\nclass Repo:\n    def open(self, path):\n        return load("x")\n',
    );
    expect(found.get("# note")).toBe("comment");
    expect(found.get("class")).toBe("keyword");
    expect(found.get("Repo")).toBe("type");
    expect(found.get("open")).toBe("function");
    expect(found.get("def")).toBe("keyword");
    expect(found.get("load")).toBe("function");
    expect(found.get('"x"')).toBe("string");
  });

  it("colours JSON values, not keys", async () => {
    const found = await colours("JSON", '{"name": "cluediff", "private": true, "deps": null}\n');
    expect(found.get('"cluediff"')).toBe("string");
    expect(found.get("true")).toBe("keyword");
    expect(found.get("null")).toBe("keyword");
    expect(found.has('"name"')).toBe(false);
  });

  it("colours Markdown", async () => {
    const found = await colours(
      "Markdown",
      "# Title\n\nSee [docs](https://example.com) and `code`.\n\n<!-- hidden -->\n\n```ts\nconst answer = 42;\n```\n\n    indented();\n",
    );
    expect(found.get(" Title")).toBe("keyword");
    expect(found.get("#")).toBe("comment");
    expect(found.get("docs")).toBe("function");
    expect(found.get("https://example.com")).toBe("function");
    expect(found.get("code")).toBe("string");
    expect(found.get("`")).toBe("comment");
    expect(found.get("<!-- hidden -->")).toBe("comment");
    // Code blocks stay plain: only inline code is coloured.
    expect(found.has("const answer = 42;")).toBe(false);
    expect(found.has("indented();")).toBe(false);
  });

  it("makes Markdown the active language anywhere in the file", async () => {
    const support = await LANGUAGES.find((d) => d.name === "Markdown")!.load();
    const doc = "# Title\n\nText.\n";
    const state = EditorState.create({ doc, extensions: support });
    ensureSyntaxTree(state, doc.length, 1000);
    expect(support.language.isActiveAt(state, 3)).toBe(true);
    expect(support.language.isActiveAt(state, 10)).toBe(true);
  });

  it("colours class methods, not object keys", async () => {
    const found = await colours("TypeScript", "class Foo {\n  bar() {}\n}\nconst o = { key: 1 };\n");
    expect(found.get("bar")).toBe("function");
    expect(found.has("key")).toBe(false);
  });

  it("colours CSS", async () => {
    const found = await colours("CSS", '/* box */\n.box > div { content: "x"; }\n');
    expect(found.get("/* box */")).toBe("comment");
    expect(found.get("box")).toBe("type");
    expect(found.get("div")).toBe("type");
    expect(found.get('"x"')).toBe("string");
  });

  it("colours CSS functions, not units", async () => {
    const found = await colours("CSS", ".a { width: calc(100% - 1px); color: rgb(0 0 0); }\n");
    expect(found.get("calc")).toBe("function");
    expect(found.get("rgb")).toBe("function");
    expect(found.has("%")).toBe(false);
    expect(found.has("px")).toBe(false);
  });

  it("uses only the five syntax tokens", () => {
    const rules = highlightStyle.module?.getRules() ?? "";
    const tokens = new Set([...rules.matchAll(/var\(--([\w-]+)\)/g)].map((m) => m[1]));
    expect([...tokens].sort()).toEqual([
      "syntax-comment",
      "syntax-function",
      "syntax-keyword",
      "syntax-string",
      "syntax-type",
    ]);
  });
});

/**
 * The language a side of the diff view gets as its file changes (a rename, or
 * another file in the same view). On EditorStates, without a page: the view
 * dispatches the same effects. Own language descriptions, so whether a parser
 * is loaded doesn't depend on the other tests.
 */
describe("a side's language in the diff view", () => {
  const rust = new LanguageSupport(LRLanguage.define({ name: "rust", parser: rustParser }));
  const json = new LanguageSupport(LRLanguage.define({ name: "json", parser: jsonParser }));
  const loadedRust = LanguageDescription.of({ name: "Rust", support: rust });
  const loadedJson = LanguageDescription.of({ name: "JSON", support: json });
  /** A parser still loading: its promise never settles. */
  const loadingJson = () =>
    LanguageDescription.of({ name: "JSON", load: () => new Promise<LanguageSupport>(() => {}) });

  /** The name of the side's active language, or null for plain text. */
  const active = (state: EditorState) => state.facet(language)?.name ?? null;
  const side = (description: LanguageDescription | null) =>
    EditorState.create({ doc: "{}", extensions: initialLanguage(description) });
  const after = (state: EditorState, effect: StateEffect<unknown> | null) =>
    effect ? state.update({ effects: effect }).state : state;

  it("is coloured from the start when the parser is already loaded", () => {
    expect(active(side(loadedRust))).toBe("rust");
  });

  it("is plain text until the parser has loaded", () => {
    expect(active(side(loadingJson()))).toBeNull();
  });

  it("switches at once to a parser that is already loaded", () => {
    const state = side(loadedRust);
    const { effect, load } = switchLanguage(state, loadedJson);
    expect(active(after(state, effect))).toBe("json");
    expect(load).toBeNull();
  });

  it("never keeps the earlier file's parser while the new one loads", () => {
    const state = side(loadedRust);
    const description = loadingJson();
    const { effect, load } = switchLanguage(state, description);
    expect(active(after(state, effect))).toBeNull();
    expect(load).toBe(description);
  });

  it("gets the new parser once it has loaded: plain text first, then coloured", async () => {
    // The sequence the view runs: switch, load the parser it names, apply it.
    const description = LanguageDescription.of({ name: "JSON", load: async () => json });
    const rustSide = side(loadedRust);
    const { effect, load } = switchLanguage(rustSide, description);
    const plain = after(rustSide, effect);
    expect(active(plain)).toBeNull();
    if (!load) throw new Error("expected a parser to load");

    const support = await load.load();
    const coloured = after(plain, setLanguage(plain, support));
    expect(active(coloured)).toBe("json");
    // A second load of the same parser changes nothing.
    expect(setLanguage(coloured, support)).toBeNull();
  });

  it("drops the parser when the file becomes plain text", () => {
    const state = side(loadedRust);
    const { effect, load } = switchLanguage(state, null);
    expect(active(after(state, effect))).toBeNull();
    expect(load).toBeNull();
  });

  it("is left alone when it already has the right language", () => {
    expect(switchLanguage(side(loadedRust), loadedRust)).toEqual({ effect: null, load: null });
    expect(switchLanguage(side(null), null)).toEqual({ effect: null, load: null });
    expect(setLanguage(side(loadedRust), rust)).toBeNull();
  });
});
