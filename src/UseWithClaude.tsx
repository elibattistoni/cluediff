import { useCallback, useEffect, useRef, useState } from "react";
import type { Backend, UseWithClaude as Facts } from "./backend";
import { CANCELLED } from "./backend/types";
import { errorMessage } from "./compare";
import { Button, CloseIcon, IconButton } from "./ui";
import { commandActions, commandLine, pluginBlocked } from "./claudeSetup";

interface Props {
  backend: Backend;
  onClose: () => void;
}

/** What the panel is doing: nothing, or one install or removal at a time. */
type Busy = null | "installCommand" | "removeCommand" | "installPlugin";

/**
 * "Use with Claude Code" (CD-399), from the ClueDiff menu: installs the
 * `cluediff` command, then the Claude Code plugin, showing everything the
 * plugin installs before it does. A native modal dialog: the app behind it
 * can't take the focus; Esc or the close button closes it.
 */
export function UseWithClaude({ backend, onClose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [facts, setFacts] = useState<Facts | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<Busy>(null);
  const [done, setDone] = useState<string | null>(null);

  const load = useCallback(
    () =>
      backend.useWithClaude().then(
        (next) => setFacts(next),
        (e: unknown) => setError(errorMessage(e)),
      ),
    [backend],
  );

  useEffect(() => {
    dialog.current?.showModal();
    void load();
  }, [load]);

  const run = (what: Exclude<Busy, null>, action: () => Promise<void>, success: string) => {
    setBusy(what);
    setError(null);
    setDone(null);
    action()
      .then(
        () => setDone(success),
        (e: unknown) => {
          // The user closed macOS's password prompt: nothing went wrong.
          if (e !== CANCELLED) setError(errorMessage(e));
        },
      )
      .then(load)
      .finally(() => setBusy(null));
  };

  const close = () => {
    dialog.current?.close();
    onClose();
  };

  return (
    <dialog
      ref={dialog}
      className="use-with-claude"
      aria-labelledby="use-with-claude-title"
      onCancel={(event) => {
        event.preventDefault();
        if (busy === null) close();
      }}
    >
      <div className="ask-card-header">
        <h1 id="use-with-claude-title" className="use-with-claude-title">
          Use with Claude Code
        </h1>
        <IconButton
          className="ask-card-close"
          icon={<CloseIcon />}
          label="Close"
          disabled={busy !== null}
          onClick={close}
        />
      </div>
      <div className="ask-card-body">
        {facts === null ? (
          error === null ? (
            <p className="muted">Looking at what's installed…</p>
          ) : (
            <p className="ask-card-problem">{error}</p>
          )
        ) : (
          <>
            <section className="use-with-claude-step" aria-labelledby="use-with-claude-command">
              <h2 id="use-with-claude-command">1. The cluediff command</h2>
              <p>
                <code>cluediff [path]</code> opens a worktree, or a file's diff, in ClueDiff from
                a terminal. The plugin's button runs it.
              </p>
              <p>{commandLine(facts.command.state, facts.link)}</p>
              {facts.command.problem !== null && commandActions(facts.command.state).install ? (
                <p className="ask-card-problem">{facts.command.problem}</p>
              ) : (
                <div className="ask-card-actions">
                  {commandActions(facts.command.state).remove && (
                    <Button
                      disabled={busy !== null}
                      onClick={() => run("removeCommand", backend.removeCommand, "The command was removed.")}
                    >
                      {busy === "removeCommand" ? "Removing…" : "Remove command"}
                    </Button>
                  )}
                  {commandActions(facts.command.state).install && (
                    <Button
                      variant="primary"
                      disabled={busy !== null}
                      onClick={() =>
                        run("installCommand", backend.installCommand, "The command is installed.")
                      }
                    >
                      {busy === "installCommand" ? "Installing…" : "Install command"}
                    </Button>
                  )}
                </div>
              )}
            </section>

            <section className="use-with-claude-step" aria-labelledby="use-with-claude-plugin">
              <h2 id="use-with-claude-plugin">2. The Claude Code plugin</h2>
              {facts.plugin.kind === "installed" ? (
                <p>
                  Installed. It shows in new Claude Code sessions, or after{" "}
                  <code>/reload-plugins</code>.
                </p>
              ) : (
                <>
                  <p>It adds two things to your Claude Code, for your user:</p>
                  <ul>
                    <li>
                      A button above the prompt, e.g.{" "}
                      <code>[ Open in ClueDiff: my-branch · 4 files ]</code>, when the worktree
                      Claude is changing has changes. It reads the worktree with git, read-only,
                      and runs <code>cluediff</code> on it when you press it.
                    </li>
                    <li>
                      A skill: when you ask Claude to "open this in ClueDiff", it runs{" "}
                      <code>cluediff</code> on the worktree or file you mean.
                    </li>
                  </ul>
                  <p>ClueDiff installs it with your Claude Code, by running:</p>
                  <pre className="use-with-claude-code">{facts.pluginCommands.join("\n")}</pre>
                  <p className="ask-card-note muted">
                    From this version's release of the public repository, folder{" "}
                    <code>claude-code-plugin</code>: its code is there to read.
                  </p>
                  <details>
                    <summary>The skill's text</summary>
                    <pre className="use-with-claude-code use-with-claude-skill">{facts.skill}</pre>
                  </details>
                  {pluginBlocked(facts.command.state, facts.plugin) !== null ? (
                    <p className="ask-card-problem">{pluginBlocked(facts.command.state, facts.plugin)}</p>
                  ) : (
                    <div className="ask-card-actions">
                      <Button
                        variant="primary"
                        disabled={busy !== null}
                        onClick={() =>
                          run(
                            "installPlugin",
                            backend.installPlugin,
                            "The plugin is installed: start a new Claude Code session to see the button.",
                          )
                        }
                      >
                        {busy === "installPlugin" ? "Installing…" : "Install plugin"}
                      </Button>
                    </div>
                  )}
                </>
              )}
            </section>
            {done !== null && <p role="status">{done}</p>}
            {error !== null && <p className="ask-card-problem">{error}</p>}
          </>
        )}
      </div>
    </dialog>
  );
}
