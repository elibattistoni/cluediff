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

const WORD = /[\p{L}\p{N}_]/u;
const SPACE = /\s/;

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
  for (const line of answer.split("\n")) {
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
  const parts: Inline[] = [];
  let plain = "";
  const add = (part: Inline) => {
    if (plain) parts.push({ kind: "text", text: plain });
    plain = "";
    parts.push(part);
  };
  let i = 0;
  while (i < text.length) {
    const mark = text[i];
    if (mark !== "`" && mark !== "*") {
      plain += mark;
      i += 1;
      continue;
    }
    const length = runLength(text, i);
    const end = mark === "`" ? closingTicks(text, i, length) : closingStars(text, i, length);
    if (end < 0) {
      plain += text.slice(i, i + length);
      i += length;
      continue;
    }
    const inside = text.slice(i + length, end);
    if (mark === "`") add({ kind: "code", text: unpadded(inside) });
    else add({ kind: length === 2 ? "bold" : "italic", parts: inline(inside) });
    i = end + length;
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
 * same line. -1 when the stars are not formatting: a `*` between spaces, in
 * the middle of a word or a number (`a * b`, `2*3`, `x**2`), three stars or
 * more, or no closing stars.
 */
function closingStars(text: string, at: number, length: number): number {
  if (length > 2) return -1;
  const from = at + length;
  const first = text[from];
  if (first === undefined || SPACE.test(first)) return -1;
  if (at > 0 && WORD.test(text[at - 1])) return -1;
  const limit = Math.min(text.length, from + REACH);
  for (let j = from; j < limit; ) {
    if (text[j] === "\n") return -1;
    if (text[j] !== "*") {
      j += 1;
      continue;
    }
    const n = runLength(text, j);
    const after = text[j + n];
    const closes =
      n === length && j > from && !SPACE.test(text[j - 1]) && !(after && WORD.test(after));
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
