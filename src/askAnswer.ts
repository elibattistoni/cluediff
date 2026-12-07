/**
 * The little formatting an "ask why" answer may carry (T330): `code`, fenced
 * code blocks, **bold** and *italic*. The agent is told to write plain text
 * with code in backticks, and now and then formats anyway; shown raw, its
 * marks read as noise.
 *
 * The answer comes from an agent that read an untrusted repository, so it
 * is only ever split into pieces of text: the card puts each piece on the
 * page as text, in an element this file names. Nothing else is read as
 * formatting (no links, images, headings or HTML), and a mark without its
 * closing mark stays as written.
 */

/** A piece of a line of text. */
export type Inline =
  | { kind: "text"; text: string }
  | { kind: "code"; text: string }
  | { kind: "bold" | "italic"; parts: Inline[] };

/** A run of text lines, or the lines between two ``` fences. */
export type Block = { kind: "text"; parts: Inline[] } | { kind: "code"; text: string };

/**
 * How far a closing mark is looked for, in characters: without a limit, a
 * long answer made of opening marks only would take the square of its
 * length to read.
 */
const REACH = 400;

const SPACE = /\s/;
/** What may come right before opening stars. */
const OPENS_AFTER = /[\s([{"'“‘]/;
/** What may come right after closing stars. */
const CLOSES_BEFORE = /[\s.,;:!?)\]}"'”’…]/;

/** The answer as blocks, in order. Blank lines around a block are dropped. */
export function answerBlocks(answer: string): Block[] {
  const blocks: Block[] = [];
  let text: string[] = [];
  let code: string[] | null = null;
  let fence = "";
  const endText = () => {
    const kept = text.join("\n").replace(/^\s*\n/, "").trimEnd();
    if (kept.trim()) blocks.push({ kind: "text", parts: inline(kept) });
    text = [];
  };
  // Windows line ends too: a line of code must not keep its "\r".
  for (const line of answer.split(/\r?\n/)) {
    const mark = /^ {0,3}(`{3,})/.exec(line)?.[1];
    if (code) {
      // A fence closes with at least as many backticks, alone on their line.
      if (mark && mark.length >= fence.length && line.trim() === mark) {
        blocks.push({ kind: "code", text: code.join("\n") });
        code = null;
      } else {
        code.push(line);
      }
    } else if (mark && !line.slice(line.indexOf(mark) + mark.length).includes("`")) {
      endText();
      code = [];
      fence = mark;
    } else {
      text.push(line);
    }
  }
  // A fence that never closes runs to the end, as in Markdown.
  if (code) blocks.push({ kind: "code", text: code.join("\n") });
  endText();
  return blocks;
}

function inline(text: string): Inline[] {
  return pieces(text, 0, text.length, codeSpans(text));
}

/**
 * Where each piece of code is: from the place of its opening backticks to
 * the place after its closing ones. Found before bold and italic, so a star
 * inside code never counts as a mark.
 */
function codeSpans(text: string): Map<number, number> {
  const spans = new Map<number, number>();
  for (let i = 0; i < text.length; ) {
    if (text[i] !== "`") {
      i += 1;
      continue;
    }
    const length = runLength(text, i);
    const end = closingTicks(text, i, length);
    if (end >= 0) spans.set(i, end + length);
    i = end < 0 ? i + length : end + length;
  }
  return spans;
}

/** The pieces of `text` between `from` and `to`. */
function pieces(text: string, from: number, to: number, code: Map<number, number>): Inline[] {
  const parts: Inline[] = [];
  let plain = "";
  const add = (part: Inline) => {
    if (plain) parts.push({ kind: "text", text: plain });
    plain = "";
    parts.push(part);
  };
  let i = from;
  while (i < to) {
    const mark = text[i];
    if (mark !== "`" && mark !== "*") {
      plain += mark;
      i += 1;
      continue;
    }
    const length = Math.min(runLength(text, i), to - i);
    const end = mark === "`" ? (code.get(i) ?? -1) : closingStars(text, i, length, from, to, code);
    if (end < 0) {
      plain += text.slice(i, i + length);
      i += length;
    } else if (mark === "`") {
      add({ kind: "code", text: unpadded(text.slice(i + length, end - length)) });
      i = end;
    } else {
      const kind = length === 2 ? "bold" : "italic";
      add({ kind, parts: pieces(text, i + length, end, code) });
      i = end + length;
    }
  }
  if (plain) parts.push({ kind: "text", text: plain });
  return parts;
}

/** How many times the character at `at` repeats from there. */
function runLength(text: string, at: number): number {
  let n = 1;
  while (text[at + n] === text[at]) n += 1;
  return n;
}

/**
 * Where the code that opens at `at` with `length` backticks closes: the next
 * run of exactly as many, on the same line. -1 when there is none.
 */
function closingTicks(text: string, at: number, length: number): number {
  const from = at + length;
  const limit = Math.min(text.length, from + REACH);
  for (let j = from; j < limit; ) {
    if (text[j] === "\n") return -1;
    if (text[j] !== "`") {
      j += 1;
      continue;
    }
    const n = runLength(text, j);
    if (n === length && j > from) return j;
    j += n;
  }
  return -1;
}

/**
 * Where the bold (`**`) or italic (`*`) that opens at `at` closes, on the
 * same line and before `to`. -1 when the stars are not formatting.
 *
 * Stars open only at the start (`start`), after a space or after an opening
 * bracket or quote, with text right after them; they close only after text,
 * and before the end, a space or punctuation. So a star next to a slash in
 * a file pattern, in a word or a number (`2*3`, `x**2`) or between spaces
 * (`a * b`) stays as written, like three stars or more, and stars without
 * closing stars. Code is stepped over: its stars are not marks.
 */
function closingStars(
  text: string,
  at: number,
  length: number,
  start: number,
  to: number,
  code: Map<number, number>,
): number {
  if (length > 2) return -1;
  if (at > start && !OPENS_AFTER.test(text[at - 1])) return -1;
  const from = at + length;
  if (from >= to || SPACE.test(text[from])) return -1;
  const limit = Math.min(to, from + REACH);
  for (let j = from; j < limit; ) {
    if (text[j] === "\n") return -1;
    if (text[j] === "`") {
      j = code.get(j) ?? j + runLength(text, j);
      continue;
    }
    if (text[j] !== "*") {
      j += 1;
      continue;
    }
    const n = runLength(text, j);
    const closes =
      n === length &&
      j > from &&
      !SPACE.test(text[j - 1]) &&
      (j + n >= to || CLOSES_BEFORE.test(text[j + n]));
    if (closes) return j;
    j += n;
  }
  return -1;
}

/** Code between double backticks is padded with a space on each side. */
function unpadded(code: string): string {
  const padded = code.length > 2 && code.startsWith(" ") && code.endsWith(" ") && code.trim();
  return padded ? code.slice(1, -1) : code;
}
