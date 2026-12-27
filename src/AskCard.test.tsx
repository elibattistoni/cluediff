/**
 * What the "ask why" card renders in each of its states: its name, what it
 * says is sent, and the one action each state offers. Rendered to HTML,
 * without a browser.
 */
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { AskPhase, AskReason } from "./ask";
import { AskCard } from "./AskCard";
import type { AskAgents, AskLines } from "./backend";

const lines: AskLines = { side: "b", firstLine: 12, lastLine: 18 };
const nothing = () => {};
/** Only Claude Code installed: the card offers no choice. */
const CLAUDE_ONLY: AskAgents = { available: ["claude"], chosen: "claude", refused: [] };

function card(
  phase: AskPhase,
  question = "Why was this changed?",
  asked = lines,
  reason: AskReason = "commit",
  agentPrompt?: string,
  agents: AskAgents | null = CLAUDE_ONLY,
): string {
  return renderToStaticMarkup(
    <AskCard
      lines={asked}
      question={question}
      phase={phase}
      reason={reason}
      agents={agents}
      onAgent={nothing}
      agentPrompt={agentPrompt}
      onQuestion={nothing}
      onAsk={nothing}
      onStop={nothing}
      onAgain={nothing}
      onClose={nothing}
      onMove={nothing}
      onMoveBack={nothing}
    />,
  );
}

/** The text of each button, in order; not the grip, which is in every card. */
function buttons(markup: string): string[] {
  return [...markup.matchAll(/<button[^>]*>(.*?)<\/button>/g)]
    .filter((m) => !m[0].includes("ask-card-grip"))
    .map((m) => m[1].replace(/<svg.*?<\/svg>/g, "").trim());
}

describe("AskCard", () => {
  it("links what it sends to the guide, when it can open the guide", () => {
    const withLink = renderToStaticMarkup(
      <AskCard
        lines={lines}
        question="Why?"
        phase={{ kind: "compose" }}
        reason="pull"
        agents={CLAUDE_ONLY}
        onAgent={nothing}
        onQuestion={nothing}
        onAsk={nothing}
        onStop={nothing}
        onAgain={nothing}
        onClose={nothing}
        onMove={nothing}
        onMoveBack={nothing}
        onLearnMore={nothing}
      />,
    );
    expect(withLink).toContain('aria-label="Learn more about what Ask why sends, in the guide"');
    expect(withLink).toContain("the pull request&#x27;s title and description");
    expect(card({ kind: "compose" })).not.toContain("Learn more");
  });

  it("has a named grip in its header, to move it with the keyboard (CD-477)", () => {
    for (const markup of [card({ kind: "compose" }), card({ kind: "asking", ticket: 1, agent: "claude" })]) {
      expect(markup).toContain('aria-label="Move the card with the arrow keys, or put it back with Enter"');
    }
  });

  it("is a dialog named after the lines, with a named close button", () => {
    const markup = card({ kind: "compose" });
    expect(markup).toContain('role="dialog"');
    expect(markup).toContain('aria-label="Ask why: lines 12–18 of B"');
    expect(markup).toContain('aria-label="Close"');
  });

  it("is marked as a preview in every state", () => {
    for (const phase of [
      { kind: "compose" },
      { kind: "asking", ticket: 1, agent: "claude" },
      { kind: "answer", answer: { text: "Because.", cutShort: false }, agent: "claude" },
      { kind: "error", error: "No." },
    ] as AskPhase[]) {
      expect(card(phase)).toContain(
        '<span class="ask-card-tag" title="A preview: how it works may change in later versions.">Preview</span>',
      );
    }
  });

  it("says what will be sent before the question is asked", () => {
    const markup = card({ kind: "compose" });
    expect(markup).toContain('aria-label="Your question"');
    expect(markup).toContain(">Why was this changed?</textarea>");
    expect(markup).toContain(
      "Sends your question, these lines, the file, its path, its diff and B&#x27;s commit message " +
        "to Claude Code (Sonnet), on your account, only when you ask.",
    );
    // Said once, in the header's Preview tag, not again under the question.
    expect(markup.split("A preview: how it works may change in later versions.").length).toBe(2);
    // B a worktree: no commit message is sent, and the card doesn't say so.
    const worktree = card({ kind: "compose" }, "Why?", lines, null);
    expect(worktree).not.toContain("commit message");
    expect(buttons(markup)).toEqual(["", "Ask Claude Code"]);
    expect(markup).not.toContain("disabled");
  });

  it("can't ask without a question or about too many lines", () => {
    const empty = card({ kind: "compose" }, "  ");
    expect(empty).toContain("Type a question.");
    expect(empty).toMatch(/<button[^>]*disabled[^>]*>Ask Claude Code/);
    const many = card({ kind: "compose" }, "Why?", { side: "a", firstLine: 1, lastLine: 401 });
    expect(many).toContain("Select at most 400 lines");
    expect(many).toMatch(/<button[^>]*disabled[^>]*>Ask Claude Code/);
  });

  it("shows the wait with a Stop", () => {
    const markup = card({ kind: "asking", ticket: 1, agent: "claude" }, "Why two?");
    expect(markup).toContain("Why two?");
    expect(markup).toContain("Asking Claude Code…");
    expect(markup).toContain('aria-live="polite"');
    expect(buttons(markup)).toEqual(["", "Stop"]);
    expect(markup).not.toContain("<textarea");
  });

  it("shows the answer as text, and says the agent worked it out", () => {
    const text = 'Because <b>x</b> & "y".\nSecond line.';
    const markup = card({ kind: "answer", answer: { text, cutShort: false }, agent: "claude" });
    // As text: markup in an answer is shown, never rendered.
    expect(markup).toContain("Because &lt;b&gt;x&lt;/b&gt; &amp; &quot;y&quot;.\nSecond line.");
    expect(markup).toContain("Claude Code (Sonnet) worked this out from the diff.");
    expect(markup).toContain("so treat it as a likely reason, not a fact.");
    expect(markup).not.toContain("cut short");
    expect(buttons(markup)).toEqual(["", "Ask again"]);

    const cut = card({ kind: "answer", answer: { text: "Long", cutShort: true }, agent: "claude" });
    expect(cut).toContain("The answer was too long and is cut short.");
  });

  it("labels an example answer as one, in the header, the name and the note", () => {
    const markup = card({ kind: "answer", answer: { text: "Because.", cutShort: false }, example: true });
    expect(markup).not.toContain("worked this out");
    expect(markup).toContain('aria-label="Ask why, an example: lines 12–18 of B"');
    expect(markup).toContain('<span class="ask-card-tag ask-card-example">Example</span>');
    // The answer describes the card, so it is read when the card opens with it.
    const described = /aria-describedby="([^"]+)"/.exec(markup)?.[1];
    expect(described).toBeDefined();
    expect(markup).toContain(`<div class="ask-card-answer" id="${described}">`);
    expect(markup).toContain(
      "An example written for this demo. In the app, your own Claude Code or Codex answers here.",
    );
    expect(markup).not.toContain("Claude Code worked this out");
    expect(buttons(markup)).toEqual(["", "Ask again"]);
    // An agent's answer is never labelled as an example.
    const answer = card({ kind: "answer", answer: { text: "Because.", cutShort: false }, agent: "claude" });
    expect(answer).not.toContain("Example");
    expect(answer).not.toContain("an example");
  });

  it("shows the answer's code, bold and italic, and nothing else, as elements", () => {
    const text =
      "**Why:** `count` *writes* <i>the</i> [total](https://example.com).\n\n" +
      "```\nlet a = <b>1</b>;\n```";
    const markup = card({ kind: "answer", answer: { text, cutShort: false }, agent: "claude" });
    expect(markup).toContain(
      "<p><strong>Why:</strong> <code>count</code> <em>writes</em> &lt;i&gt;the&lt;/i&gt; " +
        "[total](https://example.com).</p><pre>let a = &lt;b&gt;1&lt;/b&gt;;</pre>",
    );
    expect(markup).not.toContain("<a ");
  });

  it("offers Copy for agent with an answer and its prompt, and only then", () => {
    const answer: AskPhase = { kind: "answer", answer: { text: "Because.", cutShort: false }, agent: "claude" };
    const markup = card(answer, "Why?", lines, "commit", "the prompt");
    expect(buttons(markup)).toEqual(["", "Copy for agent", "Ask again"]);
    // The status is on the page before anything is copied, so it is announced.
    expect(markup).toContain('<span class="ask-card-copied muted" role="status"></span>');
    // An example answer in the demo can be copied too.
    expect(buttons(card({ ...answer, example: true } as AskPhase, "Why?", lines, "commit", "p"))).toContain(
      "Copy for agent",
    );
    // Without a prompt (no place for it), or before an answer: no button.
    expect(buttons(card(answer))).toEqual(["", "Ask again"]);
    for (const phase of [
      { kind: "compose" },
      { kind: "asking", ticket: 1, agent: "claude" },
      { kind: "error", error: "No." },
    ] as AskPhase[]) {
      expect(buttons(card(phase, "Why?", lines, "commit", "the prompt"))).not.toContain("Copy for agent");
    }
  });

  it("offers both agents when both are installed, and asks the one chosen", () => {
    const both: AskAgents = { available: ["claude", "codex"], chosen: "codex", refused: [] };
    const markup = card({ kind: "compose" }, "Why?", lines, "commit", undefined, both);
    expect(markup).toContain('role="radiogroup" aria-label="Agent to ask"');
    expect(markup).toMatch(/aria-checked="true"[^>]*>Codex</);
    expect(buttons(markup)).toEqual(["", "Claude Code", "Codex", "Ask Codex"]);
    expect(markup).toContain("B&#x27;s commit message to Codex (GPT-6.2-Sol), on your account");
    // One installed: no choice to make.
    const codexOnly: AskAgents = { available: ["codex"], chosen: "codex", refused: [] };
    const one = card({ kind: "compose" }, "Why?", lines, "commit", undefined, codexOnly);
    expect(one).not.toContain("radiogroup");
    expect(buttons(one)).toEqual(["", "Ask Codex"]);
  });

  it("names the agent asked while it answers and under its answer", () => {
    expect(card({ kind: "asking", ticket: 1, agent: "codex" })).toContain("Asking Codex…");
    const answer = card({
      kind: "answer",
      answer: { text: "Because.", cutShort: false },
      agent: "codex",
    });
    expect(answer).toContain("Codex (GPT-6.2-Sol) worked this out from the diff.");
  });

  it("says what to install when no agent is, and can't ask", () => {
    const none: AskAgents = {
      available: [],
      chosen: null,
      refused: ["ClueDiff doesn't start the Codex at /x/codex: someone else could replace it."],
    };
    const markup = card({ kind: "compose" }, "Why?", lines, "commit", undefined, none);
    expect(markup).toContain("Ask why needs Claude Code or Codex. Install one of them and sign in");
    expect(markup).toContain("ClueDiff doesn&#x27;t start the Codex at /x/codex");
    expect(markup).not.toContain("Sends lines");
    expect(markup).toMatch(/<button[^>]*disabled[^>]*>Ask</);
    // While the agents are looked up: nothing said yet, and no ask.
    const looking = card({ kind: "compose" }, "Why?", lines, "commit", undefined, null);
    expect(looking).not.toContain("Ask why needs");
    expect(looking).toMatch(/<button[^>]*disabled[^>]*>Ask</);
  });

  it("shows what went wrong, with a way back to the question", () => {
    const markup = card({ kind: "error", error: "Claude Code: Not logged in" });
    expect(markup).toContain("Claude Code: Not logged in");
    expect(buttons(markup)).toEqual(["", "Back to the question"]);
  });
});

describe("AskCard, when the diff's comparison was dropped", () => {
  const dropped = (phase: AskPhase) =>
    renderToStaticMarkup(
      <AskCard
        lines={lines}
        question="Why a new route?"
        phase={phase}
        reason="commit"
        agents={CLAUDE_ONLY}
        onAgent={nothing}
        onQuestion={nothing}
        onAsk={nothing}
        onStop={nothing}
        onAgain={nothing}
        onClose={nothing}
        onMove={nothing}
        onMoveBack={nothing}
        onReload={nothing}
      />,
    );

  it("says why and offers Reload instead of the question to ask, or of a failed ask", () => {
    for (const phase of [{ kind: "compose" }, { kind: "error", error: "Took too long." }] as const) {
      const markup = dropped(phase);
      expect(markup).toContain("older than the comparisons ClueDiff keeps");
      expect(markup).toContain("Why a new route?");
      expect(markup).not.toContain("<textarea");
      expect(buttons(markup)).toEqual(["", "Reload"]);
    }
  });

  it("keeps why the last ask failed", () => {
    expect(dropped({ kind: "error", error: "Took too long." })).toContain("Took too long.");
  });

  it("keeps an answer and a running ask", () => {
    for (const phase of [
      { kind: "asking", ticket: 1, agent: "claude" },
      { kind: "answer", answer: { text: "Because.", cutShort: false }, agent: "claude" },
    ] as const) {
      expect(dropped(phase)).not.toContain("Reload");
    }
  });
});
