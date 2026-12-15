import type { ReactNode } from "react";
import { answerBlocks, type Inline } from "./askAnswer";

/**
 * Text someone else wrote (an agent's answer, a pull request's description)
 * with the little formatting `askAnswer.ts` knows: code, bold and italic.
 * Every piece goes on the page as text: nothing in it is ever HTML, a link
 * or a picture.
 */
export function FormattedText({ text }: { text: string }) {
  return answerBlocks(text).map((block, n) =>
    // The index is the key: a text's blocks never change.
    block.kind === "code" ? <pre key={n}>{block.text}</pre> : <p key={n}>{formatted(block.parts)}</p>,
  );
}

function formatted(parts: Inline[]): ReactNode[] {
  return parts.map((part, n) => {
    if (part.kind === "text") return part.text;
    if (part.kind === "code") return <code key={n}>{part.text}</code>;
    if (part.kind === "bold") return <strong key={n}>{formatted(part.parts)}</strong>;
    return <em key={n}>{formatted(part.parts)}</em>;
  });
}
