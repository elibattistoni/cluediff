import { highlightTree } from "@lezer/highlight";
import { describe, expect, it } from "vitest";
import {
  highlightStyle,
  LANGUAGES,
  languageOf,
  SYNTAX_SIZE_LIMIT,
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
      "# Title\n\nSee [docs](https://example.com) and `code`.\n\n<!-- hidden -->\n",
    );
    expect(found.get(" Title")).toBe("keyword");
    expect(found.get("#")).toBe("comment");
    expect(found.get("docs")).toBe("function");
    expect(found.get("https://example.com")).toBe("function");
    expect(found.get("code")).toBe("string");
    expect(found.get("`")).toBe("comment");
    expect(found.get("<!-- hidden -->")).toBe("comment");
  });

  it("colours CSS", async () => {
    const found = await colours("CSS", '/* box */\n.box > div { content: "x"; }\n');
    expect(found.get("/* box */")).toBe("comment");
    expect(found.get("box")).toBe("type");
    expect(found.get("div")).toBe("type");
    expect(found.get('"x"')).toBe("string");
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
