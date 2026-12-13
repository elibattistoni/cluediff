import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { AgentKind, Backend, UseWithAgents as Facts } from "./backend";
import { copyText } from "./clipboard";
import { errorMessage } from "./compare";
import { Button, CloseIcon, IconButton } from "./ui";
import { commandActions, commandLine, latestOnly, pluginBlocked, terminalLines } from "./agentSetup";

interface Props {
  backend: Backend;
  onClose: () => void;
}

/** What the panel is doing: nothing, or one install or removal at a time. */
type Busy = null | "installCommand" | "removeCommand" | AgentKind | "handler";

/** How long a Copy button reads "Copied". */
const COPIED_MS = 2500;

/**
 * "Use with Claude Code / Codex" (CD-399), from the ClueDiff menu: installs the
 * `cluediff` command, the plugins and the Codex file handler. The panel
 * previews each plugin before installing it. Where the command's folder needs a
 * password, it shows the line to paste into Terminal instead of a button:
 * ClueDiff never asks for the password (see `install.rs`). A native modal
 * dialog: the app behind it can't take the focus; Esc or the close button
 * closes it.
 */
export function UseWithAgents({ backend, onClose }: Props) {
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
        backend.useWithAgents(),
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
      className="use-with-agents"
      aria-labelledby="use-with-agents-title"
      onCancel={(event) => {
        event.preventDefault();
        if (busy === null) close();
      }}
    >
      <div className="ask-card-header">
        <h1 id="use-with-agents-title" className="use-with-agents-title">
          Use with Claude Code / Codex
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
            <section className="use-with-agents-step" aria-labelledby="use-with-agents-command">
              <h2 id="use-with-agents-command">The cluediff command</h2>
              <p>
                <code>cluediff [path]</code> opens a worktree, or a file's diff, in ClueDiff from
                a terminal. Both plugins use it.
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
                    <div key={line} className="use-with-agents-terminal">
                      <p>{label}</p>
                      {/* Wrapped, never cut: what is copied is all on screen. */}
                      <pre className="use-with-agents-code use-with-agents-line">{line}</pre>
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

            {(["claude", "codex"] as const).map((agent) => (
              <AgentSection
                key={agent}
                agent={agent}
                facts={facts}
                busy={busy}
                install={() => run(agent, () => backend.installPlugin(agent))}
                enable={() => run("handler", backend.enableCodexHandler)}
              />
            ))}
            {loadError !== null && <p className="ask-card-problem">{loadError}</p>}
            {error !== null && <p role="alert" className="ask-card-problem">{error}</p>}
          </>
        )}
      </div>
    </dialog>
  );
}

interface AgentProps {
  facts: Facts;
  agent: AgentKind;
  busy: Busy;
  install: () => void;
  enable: () => void;
}

/** Missing agents get setup guidance, never an install button. */
export function AgentSection({ facts, agent, busy, install, enable }: AgentProps) {
  const { status, commands } = facts[agent];
  if (status.kind === "unavailable") {
    return <p className="ask-card-note muted">{status.error}</p>;
  }
  const codex = agent === "codex";
  const name = codex ? "Codex" : "Claude Code";
  const blocked = pluginBlocked(facts.command.state, status);
  const handler = codex ? facts.handler : null;
  return (
    <section className="use-with-agents-step" aria-label={name}>
      <h2>{name}</h2>
      {status.kind === "installed" ? (
        <p>
          Plugin installed. {codex ? "Start a new Codex session." : <>Start a new session or run <code>/reload-plugins</code>.</>}
        </p>
      ) : status.kind === "turnedOff" ? (
        <p>
          Plugin installed but turned off. {codex ? (
            <>Enable Open in ClueDiff in Codex’s plugin settings.</>
          ) : (
            <>Turn it on in <code>/plugin</code> or run <code>claude plugin enable {facts.pluginId} --scope user</code>.</>
          )}
        </p>
      ) : (
        <>
          <p>
            Ask {name} to “open this in ClueDiff”. The plugin adds a skill that runs{" "}
            <code>cluediff</code> on the worktree or file you mean.
          </p>
          {!codex && (
            <p>
              It also adds one button above the prompt per session. It follows the last
              worktree Claude edited and hides when that worktree has no changes.
              It reads the branch and file count with Git and opens the worktree when pressed.
            </p>
          )}
          <details>
            <summary>Read the skill</summary>
            <pre className="use-with-agents-code use-with-agents-skill">{facts.skill}</pre>
          </details>
          <p>
            ClueDiff runs these commands to install the plugin from this release into{" "}
            <code>{codex ? "~/.codex" : "~/.claude"}</code>.
          </p>
          <pre className="use-with-agents-code use-with-agents-line">{commands.join("\n")}</pre>
          <p className="ask-card-note muted">
            If you use <code>{codex ? "CODEX_HOME" : "CLAUDE_CONFIG_DIR"}</code>, run the commands
            yourself with it set.
          </p>
          {blocked !== null ? (
            <p className="ask-card-problem">{blocked}</p>
          ) : (
            <div className="ask-card-actions">
              <Button variant="primary" disabled={busy !== null} onClick={install}>
                {busy === agent ? "Installing…" : `Install ${name} plugin`}
              </Button>
            </div>
          )}
        </>
      )}
      {handler && (
        <>
          <h3>Open with ClueDiff</h3>
          <p>
            In ChatGPT desktop, right-click a changed file in Review and choose{" "}
            <strong>Open with → ClueDiff</strong> to see its diff in any local project.
          </p>
          {handler.kind === "enabled" ? (
            <p role="status">Enabled. Restart ChatGPT to see the menu item.</p>
          ) : handler.kind === "blocked" ? (
            <p className="ask-card-problem">{handler.error}</p>
          ) : (
            <>
              <p>
                Adds the ClueDiff icon and launcher to <code>~/.codex/config.toml</code>.
                No plugin or terminal command required. Restart ChatGPT after enabling.
              </p>
              <pre className="use-with-agents-code use-with-agents-line">{handler.launcher}</pre>
              <div className="ask-card-actions">
                <Button disabled={busy !== null} onClick={enable}>
                  {busy === "handler" ? "Enabling…" : "Enable Open with ClueDiff"}
                </Button>
              </div>
            </>
          )}
          <p className="ask-card-note muted">
            For the whole worktree, add an <strong>Open in ClueDiff</strong> action in each
            project’s Environment settings. Use <code>cluediff "$PWD"</code> after installing the command.
          </p>
        </>
      )}
    </section>
  );
}
