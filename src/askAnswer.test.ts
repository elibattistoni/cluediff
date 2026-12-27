import { describe, expect, it } from "vitest";
import { answerBlocks, type Block, type Inline } from "./askAnswer";
import { cpuMs } from "./testing/cpuMs";

/** The blocks written back with tags, to read a test at a glance. */
function tagged(answer: string): string {
  const inline = (parts: Inline[]): string =>
    parts
      .map((part) => {
        if (part.kind === "text") return part.text;
        if (part.kind === "code") return `<c>${part.text}</c>`;
        const tag = part.kind === "bold" ? "b" : "i";
        return `<${tag}>${inline(part.parts)}</${tag}>`;
      })
      .join("");
  const block = (b: Block) => (b.kind === "code" ? `<pre>${b.text}</pre>` : inline(b.parts));
  return answerBlocks(answer).map(block).join("|");
}

describe("answerBlocks", () => {
  it("leaves plain text as it is, line breaks included", () => {
    expect(tagged("First line.\nSecond line.\n\nNew paragraph.")).toBe(
      "First line.\nSecond line.\n\nNew paragraph.",
    );
  });

  it("reads code, bold and italic", () => {
    expect(tagged("**What it says:** `count` *writes* the total.")).toBe(
      "<b>What it says:</b> <c>count</c> <i>writes</i> the total.",
    );
    expect(tagged("**the `run` call** and *an **inner** one*")).toBe(
      "<b>the <c>run</c> call</b> and <i>an <b>inner</b> one</i>",
    );
  });

  it("reads nothing inside code", () => {
    expect(tagged("`a * b * c` and `**kwargs`")).toBe("<c>a * b * c</c> and <c>**kwargs</c>");
    expect(tagged("`` a `tick` inside ``")).toBe("<c>a `tick` inside</c>");
  });

  it("keeps stars that are not formatting", () => {
    for (const text of [
      "a * b * c",
      "2*3*4",
      "x**2 + y**2",
      "snake_case_name and _private_",
      "a list:\n* one\n* two",
      "***three stars***",
      "an *opening star only",
      "a `tick only",
      "glob: src/**/*.ts",
      "Use src/**/*.ts and test/**/*.ts.",
      "a/*.ts b/*.ts",
      "f(*args, **kwargs)",
    ]) {
      expect(tagged(text)).toBe(text);
    }
  });

  it("reads stars next to brackets, quotes and punctuation", () => {
    expect(tagged("(*see below*), \"**done**\". *Then:* more")).toBe(
      "(<i>see below</i>), \"<b>done</b>\". <i>Then:</i> more",
    );
  });

  it("steps over code when it looks for closing stars", () => {
    expect(tagged("*Use `*.ts` for sources*")).toBe("<i>Use <c>*.ts</c> for sources</i>");
    expect(tagged("**a `x**y` b**")).toBe("<b>a <c>x**y</c> b</b>");
    // A backtick without its closing one stays as written.
    expect(tagged("*a `b c*")).toBe("<i>a `b c</i>");
  });

  it("reads Windows line ends like the others", () => {
    const answer = "Text\n\n```\nlet a = 1;\nlet b = 2;\n```\nAfter *it*.\n";
    const windows = answer.replace(/\n/g, "\r\n");
    expect(answerBlocks(windows)).toEqual(answerBlocks(answer));
    expect(tagged(windows)).toBe(
      "Text|<pre>let a = 1;\nlet b = 2;</pre>|After <i>it</i>.",
    );
  });

  it("closes a mark only on its own line", () => {
    expect(tagged("*one\ntwo*")).toBe("*one\ntwo*");
    expect(tagged("`one\ntwo`")).toBe("`one\ntwo`");
  });

  it("reads a fenced block as code, whatever is in it", () => {
    expect(tagged("Before:\n\n```rust\nlet a = **b**;\n<b>x</b>\n```\n\nAfter `c`.")).toBe(
      "Before:|<pre>let a = **b**;\n<b>x</b></pre>|After <c>c</c>.",
    );
    // A fence that never closes runs to the end.
    expect(tagged("Text\n```\ncode\nmore")).toBe("Text|<pre>code\nmore</pre>");
    // Three backticks with code after them on the line are not a fence.
    expect(tagged("```not a fence``` here")).toBe("<c>not a fence</c> here");
  });

  it("reads a long answer of opening marks in little time", () => {
    const text = "*a ".repeat(21_000) + "`b";
    let read = "";
    expect(cpuMs(() => (read = tagged(text)))).toBeLessThan(1500);
    expect(read).toBe(text);
  });

  it("has nothing to show for an empty answer", () => {
    expect(answerBlocks(" \n\n ")).toEqual([]);
  });
});
