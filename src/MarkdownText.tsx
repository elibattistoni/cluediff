import { createContext, memo, type ReactNode, useContext } from "react";
import { GFM, parser } from "@lezer/markdown";
import { visibleText } from "./compare";
import { FORMATTED_FILE_LIMIT, fileText, splitSettings } from "./markdownFile";
import { withoutComments } from "./pulls";

/**
 * A pull request's description, formatted as GitHub does (T320): headings,
 * lists, tables, quotes, code, bold, italic and struck text.
 *
 * It is a stranger's text, so the parser only says where each piece is, and
 * every piece goes on the page as text in an element this file names.
 * Nothing in it becomes HTML, a link to click or a picture to load: a link
 * shows its text with the address and title in the tooltip, a picture its description,
 * and HTML stays as written, without its comments.
 */
export const MarkdownText = memo(function MarkdownText({
  text,
  limit = FORMATTED_LIMIT,
}: {
  text: string;
  /** The longest text to format, in characters; a longer one shows as typed. */
  limit?: number;
}) {
  const top = text.length > limit ? null : parsed(text);
  return top ? blocks(top, text, 0) : <p className="markdown-source">{text}</p>;
});

/**
 * Whether what GitHub leaves out shows too, as typed: HTML comments and the
 * label of a code block. In a file, not in a description.
 */
const AllShown = createContext(false);

/**
 * A whole Markdown file, formatted (CD-491). As safe as a description, with
 * three differences: the settings at its top (between "---" lines) are a code
 * block, a longer text is formatted, and HTML comments and the labels of code
 * blocks show as typed: in a file such as SKILL.md they can hold instructions
 * for an agent, so who reviews it must see them.
 */
export const MarkdownFile = memo(function MarkdownFile({ text }: { text: string }) {
  if (text.length > FORMATTED_FILE_LIMIT) {
    return (
      <p className="muted">
        Too long to show formatted: {text.length.toLocaleString("en")} characters, and the limit is{" "}
        {FORMATTED_FILE_LIMIT.toLocaleString("en")}.
      </p>
    );
  }
  if (!text.trim()) return <p className="muted">This file is empty.</p>;
  const { settings, body } = splitSettings(fileText(text));
  return (
    <AllShown.Provider value={true}>
      {settings !== null && <pre>{settings}</pre>}
      {/* The limit is on the file: hidden characters made visible take more room. */}
      <MarkdownText text={body} limit={Infinity} />
    </AllShown.Provider>
  );
});

/** What follows the backticks that open a code block (e.g. "sh"). */
function CodeLabel({ written }: { written: string }) {
  return useContext(AllShown) && written ? <span className="markdown-label">{written}</span> : null;
}

/** A piece of HTML, as typed. */
function Html({ written, block = false }: { written: string; block?: boolean }) {
  const inFile = useContext(AllShown);
  const shown = inFile ? written : withoutComments(written);
  if (!block) return shown;
  return shown.trim() ? <p className={inFile ? "markdown-source" : undefined}>{shown}</p> : null;
}

/** The text's tree; `null` when it is nested so deep that the parser itself overflows the stack. */
function parsed(text: string): Node | null {
  try {
    return markdown.parse(text).topNode;
  } catch {
    return null;
  }
}

const markdown = parser.configure(GFM);
type Node = ReturnType<typeof markdown.parse>["topNode"];

/** GitHub's own limit for a description; a longer text isn't worth the parser's time. */
const FORMATTED_LIMIT = 65_536;

/** How many elements deep the formatting goes: 60,000 ">" would be as many boxes inside each other. */
const DEPTH_LIMIT = 40;

/** The marks of the formatting itself, not shown. */
const MARKS = new Set([
  "HeaderMark",
  "QuoteMark",
  "ListMark",
  "LinkMark",
  "EmphasisMark",
  "StrikethroughMark",
  "CodeMark",
  "CodeInfo",
]);

function children(node: Node): Node[] {
  const found: Node[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling) found.push(child);
  return found;
}

const source = (node: Node, text: string) => text.slice(node.from, node.to);

/** The blocks inside `node`. */
function blocks(node: Node, text: string, depth: number): ReactNode {
  if (depth > DEPTH_LIMIT) return <p>{source(node, text)}</p>;
  return children(node)
    .filter((child) => !MARKS.has(child.name))
    // The place is the key: a text's blocks never change.
    .map((child) => <Block key={child.from} node={child} text={text} depth={depth + 1} />);
}

function Block({ node, text, depth }: { node: Node; text: string; depth: number }): ReactNode {
  const heading = /^(?:ATX|Setext)Heading(\d)$/.exec(node.name);
  if (heading) {
    const level = Number(heading[1]);
    // Below the title of the pull request, which is an h2.
    const H = (["h3", "h4", "h5", "h6"] as const)[Math.min(level, 4) - 1];
    return <H className={`markdown-h${level}`}>{inline(node, text, depth)}</H>;
  }
  switch (node.name) {
    case "BulletList":
      return <ul>{blocks(node, text, depth)}</ul>;
    case "OrderedList": {
      const first = node.firstChild?.firstChild;
      return <ol start={first ? parseInt(source(first, text), 10) : 1}>{blocks(node, text, depth)}</ol>;
    }
    case "ListItem":
      return <li className={node.getChild("Task") ? "markdown-task" : undefined}>{blocks(node, text, depth)}</li>;
    case "Task": {
      const mark = node.firstChild!;
      return (
        <p>
          <input type="checkbox" disabled checked={/x/i.test(source(mark, text))} />
          {inline(node, text, depth, mark.to)}
        </p>
      );
    }
    case "Blockquote":
      return <blockquote>{blocks(node, text, depth)}</blockquote>;
    case "FencedCode":
    case "CodeBlock": {
      const label = node.getChild("CodeInfo");
      const code = node.getChildren("CodeText").map((line) => source(line, text)).join("");
      return (
        <pre>
          {label && <CodeLabel written={source(label, text)} />}
          {code}
        </pre>
      );
    }
    case "HorizontalRule":
      return <hr />;
    case "Table":
      return <Table node={node} text={text} depth={depth} />;
    case "Paragraph":
      return <p>{inline(node, text, depth)}</p>;
    case "CommentBlock":
    case "HTMLBlock":
      return <Html written={source(node, text)} block />;
    // The addresses of links written elsewhere: as typed.
    default:
      return <p>{source(node, text)}</p>;
  }
}

function Table({ node, text, depth }: { node: Node; text: string; depth: number }) {
  const header = node.getChild("TableHeader");
  const shown = (cell: Node | null) => cell && inline(cell, text, depth);
  return (
    // Scrolls by itself when it is wider than the text.
    <div className="markdown-table">
      <table>
        <thead>
          <tr>{header && cells(header).map((cell, n) => <th key={n}>{shown(cell)}</th>)}</tr>
        </thead>
        <tbody>
          {/* As many cells as written: a short row filled up to a wide header, many times, is millions of them. */}
          {node.getChildren("TableRow").map((row) => (
            <tr key={row.from}>{cells(row).map((cell, n) => <td key={n}>{shown(cell)}</td>)}</tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** A row's cells in order. The parser leaves out empty ones, so they are counted by the "|" around them. */
function cells(row: Node): (Node | null)[] {
  const found: (Node | null)[] = [];
  let cell: Node | null = null;
  children(row).forEach((child, n) => {
    if (child.name === "TableCell") {
      cell = child;
    } else if (n > 0) {
      found.push(cell);
      cell = null;
    }
  });
  if (cell) found.push(cell);
  return found;
}

/** The text of `node` between two places, with its formatting. */
function inline(node: Node, text: string, depth: number, from = node.from, to = node.to): ReactNode {
  if (depth > DEPTH_LIMIT) return text.slice(from, to);
  const parts: ReactNode[] = [];
  let at = from;
  for (const child of children(node)) {
    if (child.from < from || child.to > to) continue;
    parts.push(text.slice(at, child.from), piece(child, text, depth + 1));
    at = child.to;
  }
  parts.push(text.slice(at, to));
  return parts;
}

function piece(node: Node, text: string, depth: number): ReactNode {
  if (MARKS.has(node.name)) return null;
  const key = node.from;
  switch (node.name) {
    case "StrongEmphasis":
      return <strong key={key}>{inline(node, text, depth)}</strong>;
    case "Emphasis":
      return <em key={key}>{inline(node, text, depth)}</em>;
    case "Strikethrough":
      return <del key={key}>{inline(node, text, depth)}</del>;
    case "InlineCode":
      return <code key={key}>{codeText(node, text)}</code>;
    case "Link":
    case "Image": {
      const [open, close] = node.getChildren("LinkMark");
      // After the text, which can hold an address of its own.
      const address = node.getChildren("URL").find((url) => close && url.from > close.from);
      // "[T320]", or a link whose address is elsewhere in the text: as typed.
      if (!address || !open || !close) return source(node, text);
      // The tooltip has the link's title too, which can say anything.
      const title = node.getChild("LinkTitle");
      const where = source(address, text) + (title ? ` ${source(title, text)}` : "");
      const named = text.slice(open.to, close.from).trim() !== "";
      const label = named ? inline(node, text, depth, open.to, close.from) : source(address, text);
      return (
        <span key={key} className="markdown-link" title={where}>
          {node.name === "Image" ? <>[picture: {label}]</> : label}
        </span>
      );
    }
    case "Autolink":
      return source(node, text).slice(1, -1);
    case "Comment":
      return <Html key={key} written={source(node, text)} />;
    case "HardBreak":
      return <br key={key} />;
    case "Escape":
      return source(node, text).slice(1);
    case "Entity":
      return entity(source(node, text));
    default:
      return source(node, text);
  }
}

/**
 * What is between the backticks, on one line: without the marks and the
 * indentation of the quote or list around it. Code padded with a space on
 * each side loses them.
 */
function codeText(node: Node, text: string): string {
  let code = "";
  let at = node.firstChild!.to;
  for (const mark of children(node).slice(1)) {
    code += text.slice(at, mark.from);
    at = mark.to;
  }
  code = code.replace(/\n[ \t]*/g, " ");
  return code.trim() && code.startsWith(" ") && code.endsWith(" ") ? code.slice(1, -1) : code;
}

const ENTITIES = new Map([
  ["amp", "&"],
  ["lt", "<"],
  ["gt", ">"],
  ["quot", '"'],
  ["apos", "'"],
  ["nbsp", "\u00a0"],
]);

/** The character an entity stands for, shown if it is a hidden one; an unknown entity as typed. */
function entity(written: string): string {
  const name = written.slice(1, -1);
  const code = /^#x/i.test(name) ? parseInt(name.slice(2), 16) : name.startsWith("#") ? parseInt(name.slice(1), 10) : NaN;
  if (code > 0 && code <= 0x10ffff) return visibleText(String.fromCodePoint(code));
  return ENTITIES.get(name) ?? written;
}
