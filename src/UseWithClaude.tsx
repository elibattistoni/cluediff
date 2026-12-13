import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Backend, UseWithClaude as Facts } from "./backend";
import { copyText } from "./clipboard";
import { errorMessage } from "./compare";
import { Button, CloseIcon, IconButton } from "./ui";
import { commandActions, commandLine, latestOnly, pluginBlocked, terminalLines } from "./claudeSetup";

interface Props {
  backend: Backend;
  onClose: () => void;
}

/** What the panel is doing: nothing, or one install or removal at a time. */
type Busy = null | "installCommand" | "removeCommand" | "installPlugin";

/** How long a Copy button reads "Copied". */
const COPIED_MS = 2500;

/**
 * "Use with Claude Code" (CD-399), from the ClueDiff menu: installs the
 * `cluediff` command, then the Claude Code plugin, showing everything the
 * plugin installs before it does. Where the command's folder needs a
 * password, it shows the line to paste into Terminal instead of a button:
 * ClueDiff never asks for the password (see `install.rs`). A native modal
 * dialog: the app behind it can't take the focus; Esc or the close button
 * closes it.
 */
export function UseWithClaude({ backend, onClose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [facts, setFacts] = useState<Facts | null>(null);
  /** Why reading what's installed failed, the last time it was read. */
  const [loadError, setLoadError] = useState<string | null>(null);
  /** Why the last install, removal or copy failed. */
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<Busy>(null);
  /** The Terminal line copied last, while its button reads "Copied". */
  const [copied, setCopied] = useState<string | null>(null);

  // Reads overlap (on focus, after an action): only the latest one counts.
  const reads = useMemo(() => latestOnly<Facts>(), []);
  const load = useCallback(
    () =>
      reads.track(
        backend.useWithClaude(),
        (next) => {
          setFacts(next);
          setLoadError(null);
        },
        (e: unknown) => setLoadError(errorMessage(e)),
      ),
    [backend, reads],
  );

  useEffect(() => {
    dialog.current?.showModal();
    void load();
    // Back from Terminal: show what the pasted line did.
    const onFocus = () => void load();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [load]);

  useEffect(() => {
    if (copied === null) return;
    const timer = setTimeout(() => setCopied(null), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);

  // Each step's own line says what changed: no message on success.
  const run = (what: Exclude<Busy, null>, action: () => Promise<void>) => {
    setBusy(what);
    setError(null);
    // What was read before it is out of date once it starts.
    reads.invalidate();
    action()
      .catch((e: unknown) => setError(errorMessage(e)))
      .then(load)
      .finally(() => setBusy(null));
  };

  const copy = (line: string) => {
    setError(null);
    copyText(line).then(
      () => setCopied(line),
      (e: unknown) => setError(`Couldn't copy: ${errorMessage(e)}`),
    );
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
          loadError === null ? (
            <p className="muted">Looking at what's installed…</p>
          ) : (
            <p className="ask-card-problem">{loadError}</p>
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
              ) : terminalLines(facts.command.state, facts.command.terminal).length > 0 ? (
                <>
                  <p>
                    This needs your password, and ClueDiff never asks for it: paste the line into
                    Terminal, which asks for it there. The panel checks again when you come back.
                  </p>
                  {terminalLines(facts.command.state, facts.command.terminal).map(({ label, line }, index, lines) => (
                    <div key={line} className="use-with-claude-terminal">
                      <p>{label}</p>
                      {/* Wrapped, never cut: what is copied is all on screen. */}
                      <pre className="use-with-claude-code use-with-claude-line">{line}</pre>
                      <div className="ask-card-actions">
                        <span className="ask-card-copied muted" role="status">
                          {copied === line ? "Copied: paste it into Terminal." : ""}
                        </span>
                        {index === lines.length - 1 && (
                          <Button disabled={busy !== null} onClick={() => void load()}>
                            Check again
                          </Button>
                        )}
                        <Button onClick={() => copy(line)}>Copy</Button>
                      </div>
                    </div>
                  ))}
                </>
              ) : (
                <div className="ask-card-actions">
                  {commandActions(facts.command.state).remove && (
                    <Button
                      disabled={busy !== null}
                      onClick={() => run("removeCommand", backend.removeCommand)}
                    >
                      {busy === "removeCommand" ? "Removing…" : "Remove command"}
                    </Button>
                  )}
                  {commandActions(facts.command.state).install && (
                    <Button
                      variant="primary"
                      disabled={busy !== null}
                      onClick={() => run("installCommand", backend.installCommand)}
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
              ) : facts.plugin.kind === "turnedOff" ? (
                <p>
                  Installed, but turned off in your Claude Code. Turn it on in <code>/plugin</code>, or
                  with <code>claude plugin enable {facts.pluginId} --scope user</code>.
                </p>
              ) : (
                <>
                  <p>It adds two things to your Claude Code, for your user:</p>
                  <ul>
                    <li>
                      A button above the prompt, e.g.{" "}
                      <code>[ Open in ClueDiff: my-branch · 4 files ]</code>, when the worktree
                      Claude is changing has changes. It reads the worktree with git, read-only,
                      and runs <code>cluediff</code> on it when you press it. One button per
                      session: if Claude works in several worktrees, it shows the last one Claude
                      edited.
                    </li>
                    <li>
                      A skill: when you ask Claude to "open this in ClueDiff", it runs{" "}
                      <code>cluediff</code> on the worktree or file you mean.
                    </li>
                  </ul>
                  <p>ClueDiff installs it with your Claude Code, by running:</p>
                  <pre className="use-with-claude-code">{facts.pluginCommands.join("\n")}</pre>
                  <p className="ask-card-note muted">
                    It goes into Claude Code's usual settings folder, <code>~/.claude</code>. If you
                    point Claude Code elsewhere with <code>CLAUDE_CONFIG_DIR</code>, run these
                    commands yourself with it set.
                  </p>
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
                        onClick={() => run("installPlugin", backend.installPlugin)}
                      >
                        {busy === "installPlugin" ? "Installing…" : "Install plugin"}
                      </Button>
                    </div>
                  )}
                </>
              )}
            </section>
            {loadError !== null && <p className="ask-card-problem">{loadError}</p>}
            {error !== null && <p className="ask-card-problem">{error}</p>}
          </>
        )}
      </div>
    </dialog>
  );
}
