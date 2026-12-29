import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { AgentKind, Backend, PluginStatus, UseWithAgents as Facts } from "./backend";
import { copyText } from "./clipboard";
import { errorMessage } from "./compare";
import type { GuideSection } from "./guide";
import { LearnMore } from "./LearnMore";
import { Button, CloseIcon, IconButton } from "./ui";
import {
  commandActions,
  commandNote,
  commandPill,
  ENVIRONMENT_ACTION,
  latestOnly,
  type Pill,
  pluginBlocked,
  pluginPill,
  pluginReadersOf,
  removePlugin,
  terminalLines,
} from "./agentSetup";

interface Props {
  backend: Backend;
  onClose: () => void;
}

/** What the panel is doing: nothing, or one install or removal at a time. */
type Busy = null | "installCommand" | "removeCommand" | AgentKind | "handler";

type Statuses = Record<AgentKind, PluginStatus | null>;

/**
 * Where what failed is: the message shows there (CD-471). A step's own buttons,
 * or the "Learn more" link in it (`-guide`), which an open Details box keeps
 * far from them.
 */
export type ErrorPlace = "command" | AgentKind | `${"command" | AgentKind}-guide` | "handler" | "environment";
export type ActionError = { at: ErrorPlace; text: string } | null;

/** How long a Copy button reads "Copied". */
const COPIED_MS = 2500;

/**
 * "Use with Claude Code / Codex" (CD-399), from the ClueDiff and Help menus
 * and the start screen: installs the `cluediff` command, the plugins and the
 * Codex file handler. Each step says in one plain sentence what the user gets,
 * with a label for its state; the technical part (the exact commands, the
 * files changed, how to remove each part) is in a Details box (CD-418). Where the command's folder needs a
 * password, it shows the line to paste into Terminal instead of a button:
 * ClueDiff never asks for the password (see `install.rs`). A native modal
 * dialog: the app behind it can't take the focus; Esc or the close button
 * closes it.
 */
export function UseWithAgents({ backend, onClose }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [facts, setFacts] = useState<Facts | null>(null);
  /** Each plugin's state, the last time its agent answered; `null` before. */
  const [statuses, setStatuses] = useState<Statuses>({ claude: null, codex: null });
  /** Why reading what's installed failed, the last time it was read. */
  const [loadError, setLoadError] = useState<string | null>(null);
  /** Why the last action failed, and where its button is. */
  const [error, setError] = useState<ActionError>(null);
  const [busy, setBusy] = useState<Busy>(null);
  /** The Terminal line copied last, while its button reads "Copied". */
  const [copied, setCopied] = useState<string | null>(null);
  /** Open with was turned on in this panel: said to screen readers once. */
  const [turnedOn, setTurnedOn] = useState(false);

  /** "Learn more": the guide in the browser; the panel says if it can't be opened. */
  const openGuide = (section: GuideSection, at: ErrorPlace) => {
    setError(null);
    void backend.openGuide(section).catch((e: unknown) => setError({ at, text: errorMessage(e) }));
  };

  // Reads overlap (on focus, after an action): only the latest one counts.
  const reads = useMemo(() => latestOnly<Facts>(), []);
  const loadFacts = useCallback(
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

  // Each agent answers for itself, so one that hangs doesn't hold up the
  // rest. The last answer stays on screen while it's asked again.
  const statusReads = useMemo(
    () => ({ claude: latestOnly<PluginStatus>(), codex: latestOnly<PluginStatus>() }),
    [],
  );
  const loadStatus = useCallback(
    (agent: AgentKind, how: "read" | "readAgain") => {
      const show = (status: PluginStatus) => setStatuses((all) => ({ ...all, [agent]: status }));
      return statusReads[agent].track(pluginReadersOf(backend)[agent][how](), show, (e: unknown) =>
        show({ kind: "unknown", error: errorMessage(e) }),
      );
    },
    [backend, statusReads],
  );
  const load = useCallback(() => {
    void loadFacts();
    void loadStatus("claude", "read");
    void loadStatus("codex", "read");
  }, [loadFacts, loadStatus]);

  useEffect(() => {
    dialog.current?.showModal();
    load();
    // Back from Terminal: show what the pasted line did.
    const onFocus = () => load();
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
    const at = what === "installCommand" || what === "removeCommand" ? "command" : what;
    setBusy(what);
    setError(null);
    // What was read before it is out of date once it starts.
    const agent = what === "claude" || what === "codex" ? what : null;
    reads.invalidate();
    if (agent !== null) statusReads[agent].invalidate();
    action()
      .then(() => {
        if (what === "handler") setTurnedOn(true);
      })
      .catch((e: unknown) => setError({ at, text: errorMessage(e) }))
      .then(() => {
        // Not waited for: an agent that hangs must not keep the panel locked.
        // "Checking…" until it answers, so Install isn't offered again.
        if (agent !== null) {
          setStatuses((all) => ({ ...all, [agent]: null }));
          void loadStatus(agent, "readAgain");
        }
        return loadFacts();
      })
      .finally(() => setBusy(null));
  };

  const copy = (line: string, at: ErrorPlace) => {
    setError(null);
    copyText(line).then(
      () => setCopied(line),
      (e: unknown) => setError({ at, text: `Couldn't copy: ${errorMessage(e)}` }),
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
        <p>
          Open your agent's work in ClueDiff without leaving the agent. Set up only what you use;
          you can remove each part later.
        </p>
        {facts === null ? (
          loadError === null ? (
            <p className="muted">Looking at what's installed…</p>
          ) : (
            <p className="ask-card-problem">{loadError}</p>
          )
        ) : (
          <>
            <CommandStep
              facts={facts}
              busy={busy}
              copied={copied}
              error={error}
              install={() => run("installCommand", backend.installCommand)}
              remove={() => run("removeCommand", backend.removeCommand)}
              checkAgain={() => {
                setError(null);
                load();
              }}
              copy={(line) => copy(line, "command")}
              learnMore={() => openGuide("terminal-command", "command-guide")}
            />

            {(["claude", "codex"] as const).map((agent, index) => (
              <AgentSection
                key={agent}
                agent={agent}
                step={index + 2}
                facts={facts}
                status={statuses[agent]}
                busy={busy}
                copied={copied}
                turnedOn={turnedOn}
                error={error}
                install={() => run(agent, () => backend.installPlugin(agent))}
                enable={() => run("handler", backend.enableCodexHandler)}
                copy={(line) => copy(line, "environment")}
                learnMore={() => openGuide(agent === "codex" ? "codex" : "claude-code", `${agent}-guide`)}
              />
            ))}
            {loadError !== null && <p className="ask-card-problem">{loadError}</p>}
          </>
        )}
      </div>
    </dialog>
  );
}

interface CommandProps {
  facts: Facts;
  busy: Busy;
  /** The line copied last, while it reads "Copied". */
  copied: string | null;
  error: ActionError;
  install: () => void;
  remove: () => void;
  checkAgain: () => void;
  copy: (line: string) => void;
  /** Opens the guide's section about the command (CD-414). */
  learnMore: () => void;
}

/** Step 1: the `cluediff` command. */
export function CommandStep({
  facts,
  busy,
  copied,
  error,
  install,
  remove,
  checkAgain,
  copy,
  learnMore,
}: CommandProps) {
  const commandId = "use-with-agents-command";
  return (
    <section className="use-with-agents-step" aria-labelledby={commandId}>
      <Heading id={commandId} level={2} title="1 · Terminal command" pill={commandPill(facts.command.state)} />
      <p>
        A command, <code>cluediff</code>, that opens ClueDiff from a terminal:{" "}
        <code>cluediff .</code> shows the folder you're in, <code>cluediff src/login.ts</code>{" "}
        that file's diff. Claude Code and Codex use it to open ClueDiff for you, so their
        plugins need it first.
      </p>
      {commandNote(facts.command.state, facts.link) !== null && (
        <p>{commandNote(facts.command.state, facts.link)}</p>
      )}
      {facts.command.problem !== null && commandActions(facts.command.state).install ? (
        // Having to move the app is the next step, not a failure: no red (CD-435).
        <p className={facts.command.mustMove ? undefined : "ask-card-problem"}>{facts.command.problem}</p>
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
                  <Button disabled={busy !== null} onClick={checkAgain}>
                    Check again
                  </Button>
                )}
                <Button onClick={() => copy(line)}>Copy</Button>
              </div>
            </div>
          ))}
        </>
      ) : null}
      {/* Above the buttons: below the row, an open Details box would part them (CD-471). */}
      <ActionProblem error={error} at="command" />
      <div className="use-with-agents-row">
        <details>
          <summary>Details</summary>
          <div className="use-with-agents-more">
            <p>
              ClueDiff adds a link at <code>{facts.link}</code> to the script inside this
              ClueDiff app, so updating the app updates the command too.
            </p>
            <p>
              Where that folder needs your password, this panel shows a line to paste into
              Terminal instead: ClueDiff never asks for your password.
            </p>
            <p>
              <LearnMore topic="the cluediff command" onOpen={learnMore} />
            </p>
            <ActionProblem error={error} at="command-guide" />
          </div>
        </details>
        {!(facts.command.problem !== null && commandActions(facts.command.state).install) &&
          terminalLines(facts.command.state, facts.command.terminal).length === 0 && (
            <div className="ask-card-actions">
              {commandActions(facts.command.state).remove && (
                <Button
                  disabled={busy !== null}
                  onClick={remove}
                >
                  {busy === "removeCommand" ? "Removing…" : "Remove command"}
                </Button>
              )}
              {commandActions(facts.command.state).install && (
                <Button
                  variant="primary"
                  disabled={busy !== null}
                  onClick={install}
                >
                  {busy === "installCommand" ? "Installing…" : "Install command"}
                </Button>
              )}
            </div>
          )}
      </div>
    </section>
  );
}

/** Brings a new message into view; a stable function, so only when it appears. */
const reveal = (message: HTMLElement | null) => message?.scrollIntoView({ block: "nearest" });

/** Why the last action failed, if its button is here (CD-471). */
function ActionProblem({ error, at }: { error: ActionError; at: ErrorPlace }) {
  if (error?.at !== at) return null;
  return (
    <p ref={reveal} role="alert" className="ask-card-problem use-with-agents-problem">
      {error.text}
    </p>
  );
}

/** A step's or a box's heading, with the label that says its state. */
function Heading({ id, level, title, pill }: { id: string; level: 2 | 3; title: string; pill?: Pill }) {
  const H = level === 2 ? "h2" : "h3";
  return (
    <div className="use-with-agents-heading">
      <H id={id}>{title}</H>
      {pill && (
        <span className={pill.on ? "use-with-agents-pill use-with-agents-pill-on" : "use-with-agents-pill"}>
          {pill.label}
        </span>
      )}
    </div>
  );
}

interface AgentProps {
  facts: Facts;
  /** Its plugin's state; `null` until the agent answers. */
  status: PluginStatus | null;
  agent: AgentKind;
  /** Its number in the panel: the command is 1. */
  step: number;
  busy: Busy;
  /** The line copied last, while it reads "Copied". */
  copied: string | null;
  /** Open with was just turned on from this panel. */
  turnedOn: boolean;
  error: ActionError;
  install: () => void;
  enable: () => void;
  copy: (line: string) => void;
  /** Opens the guide's section about this agent (CD-414). */
  learnMore: () => void;
}

/** Missing agents get setup guidance, never an install button. */
export function AgentSection({
  facts,
  status,
  agent,
  step,
  busy,
  copied,
  turnedOn,
  error,
  install,
  enable,
  copy,
  learnMore,
}: AgentProps) {
  const { commands, removeSource } = facts[agent];
  const codex = agent === "codex";
  const name = codex ? "Codex" : "Claude Code";
  const id = `use-with-agents-${agent}`;
  const blocked = pluginBlocked(facts.command.state, status);
  const hint = blocked !== null && "hint" in blocked ? blocked.hint : null;
  const handler = codex ? facts.handler : null;
  const updates = status?.kind === "outdated";
  return (
    <section className="use-with-agents-step" aria-labelledby={id}>
      <Heading
        id={id}
        level={2}
        title={`${step} · ${name}`}
        pill={codex && status?.kind === "unavailable" ? { label: "Plugin not available", on: false } : pluginPill(status)}
      />
      {status?.kind === "unavailable" ? (
        <>
          {codex && handler === null && (
            <p>
              To use <strong>Open with → ClueDiff</strong>, open Codex in the ChatGPT app once,
              then come back to this panel.
            </p>
          )}
          <p className="muted">
            {codex && "Only the plugin needs Codex CLI. "}{status.error}
            {codex && <> <LearnMore topic="using ClueDiff with Codex" onOpen={learnMore} /></>}
          </p>
          {/* Also a failed install's, if its agent is gone when asked again. */}
          <ActionProblem error={error} at={agent} />
          <ActionProblem error={error} at={`${agent}-guide`} />
        </>
      ) : (
        <>
          {codex ? (
            <p>
              The plugin lets you <strong>ask Codex</strong> to “open this in ClueDiff”, in Codex
              CLI or in the ChatGPT app. If Codex asks to run the command outside its sandbox,
              check that it names the worktree or file you requested.
            </p>
          ) : (
            <>
              <p>The plugin adds two ways to open ClueDiff from Claude Code:</p>
              <ul className="use-with-agents-list">
                <li>
                  <strong>A button above the prompt</strong>, e.g.{" "}
                  <code>Open in ClueDiff: feat/login · 3 files</code>, for the worktree Claude last
                  changed. To press it in a terminal: <kbd>Ctrl+X</kbd>, then <kbd>Tab</kbd>, then{" "}
                  <kbd>Enter</kbd> (a click works there only in <code>/tui fullscreen</code>). In the
                  Claude desktop app, click it.
                </li>
                <li>
                  <strong>Ask Claude</strong> to “open this in ClueDiff”, or “show me the diff of
                  the login page in ClueDiff”.
                </li>
              </ul>
            </>
          )}
          {status?.kind === "installed" ? (
            <p className="muted">
              {codex ? (
                "Start a new Codex session or chat to use it."
              ) : (
                <>Start a new Claude Code session, or run <code>/reload-plugins</code> in an open one.</>
              )}
            </p>
          ) : status?.kind === "outdated" ? (
            <p>
              This ClueDiff comes with version {status.shipped} of the plugin; you have {status.installed}.
              After the update, start a new {name} session.
            </p>
          ) : status?.kind === "turnedOff" ? (
            <p>
              Installed but turned off.{" "}
              {codex ? (
                <>Turn on Open in ClueDiff in Codex’s plugin settings.</>
              ) : (
                <>Turn it on in <code>/plugin</code> or run <code>claude plugin enable {facts.pluginId} --scope user</code>.</>
              )}
            </p>
          ) : blocked !== null && "error" in blocked ? (
            <p className="ask-card-problem">{blocked.error}</p>
          ) : null}
          <ActionProblem error={error} at={agent} />
          <div className="use-with-agents-row">
            <details>
              <summary>What it installs</summary>
              <div className="use-with-agents-more">
                <p>The plugin from this ClueDiff release, on GitHub. ClueDiff runs, with your {name}:</p>
                <pre className="use-with-agents-code use-with-agents-line">{commands.join("\n")}</pre>
                <p>
                  An older ClueDiff release's plugin source is removed first, once ClueDiff has
                  checked that this release is on GitHub:
                </p>
                <pre className="use-with-agents-code use-with-agents-line">{removeSource}</pre>
                {!codex && (
                  <p>
                    That also removes a copy installed for one project only. The new one works in
                    every project.
                  </p>
                )}
                <p>
                  Using <code>{codex ? "CODEX_HOME" : "CLAUDE_CONFIG_DIR"}</code>? Run the two install
                  commands yourself, with it set. To update there, follow <strong>Updating</strong> in
                  the guide: it says what to check before you remove a source.
                </p>
                <p>
                  To remove it: <code>{removePlugin(agent, facts.pluginId)}</code>
                </p>
                <details>
                  <summary>Read the skill</summary>
                  <pre className="use-with-agents-code use-with-agents-skill">{facts.skill}</pre>
                </details>
                <p>
                  <LearnMore topic={`using ClueDiff with ${name}`} onOpen={learnMore} />
                </p>
                <ActionProblem error={error} at={`${agent}-guide`} />
              </div>
            </details>
            {(status?.kind === "missing" || updates) && (blocked === null || hint !== null) && (
              <div className="use-with-agents-action">
                {hint !== null && (
                  <span id={`${id}-hint`} className="ask-card-note muted">
                    {hint}
                  </span>
                )}
                <Button
                  variant="primary"
                  disabled={busy !== null || hint !== null}
                  aria-busy={busy === agent || undefined}
                  aria-describedby={hint !== null ? `${id}-hint` : undefined}
                  onClick={install}
                >
                  {busy === agent ? (
                    <>
                      <span className="use-with-agents-spinner" aria-hidden="true" />
                      {/* One item of the button's flex row: no gap before the "…". */}
                      <span>
                        {updates ? "Updating" : "Installing"}<span className="visually-hidden"> plugin for {name}</span>…
                      </span>
                    </>
                  ) : (
                    <>
                      {updates ? "Update" : "Install"} plugin<span className="visually-hidden"> for {name}</span>
                    </>
                  )}
                </Button>
              </div>
            )}
          </div>
        </>
      )}
      {handler && (
        <OpenWith
          handler={handler}
          mustMove={facts.command.mustMove}
          busy={busy}
          turnedOn={turnedOn}
          error={error}
          enable={enable}
        />
      )}
      {/* Only the ChatGPT app and the command: shown even when no Codex CLI is found. */}
      {codex && (
        <div className="use-with-agents-box" role="group" aria-labelledby="use-with-agents-environment">
          <Heading id="use-with-agents-environment" level={3} title="Open the chat’s worktree from the ChatGPT app" />
          <p>
            The ChatGPT app can open the chat’s folder directly, without waiting for Codex.
            If Codex worked in a different folder, ask it to open that worktree instead.
          </p>
          <p>
            Install the terminal command in step 1. Once per project, open the sliders menu in a
            Worktree chat, then <strong>Detached worktree → Environment → Add action</strong>.
            Name it <strong>Open in ClueDiff</strong> and paste this command.
          </p>
          <div className="use-with-agents-copy">
            <pre className="use-with-agents-code use-with-agents-line">{ENVIRONMENT_ACTION}</pre>
            <Button onClick={() => copy(ENVIRONMENT_ACTION)}>Copy</Button>
          </div>
          <ActionProblem error={error} at="environment" />
          <span className="ask-card-note muted" role="status">
            {copied === ENVIRONMENT_ACTION ? "Copied: paste it as the action's command." : ""}
          </span>
          <p>
            Check the <strong>Environment</strong> menu in each project. The same keys can run
            a different command in another project.
            If several actions are listed, choose <strong>Open in ClueDiff</strong> from the menu.
          </p>
          <p>
            If <strong>Open in ClueDiff</strong> is the only action listed, go to <strong>Settings → Keyboard shortcuts</strong>.
            Under <strong>Coding</strong>, assign an unused shortcut to <strong>Environment action 1</strong>.
            Try it in the chat and check that ClueDiff opens the chat’s folder.
          </p>
          <p>
            If you’ve added <strong>Open in ClueDiff</strong> to this project and it still doesn’t appear
            in <strong>Environment</strong>, or the shortcut does nothing, try updating the ChatGPT app.
          </p>
        </div>
      )}
    </section>
  );
}

/** "Open with → ClueDiff" in the ChatGPT app: Codex's file handler (CD-404). */
function OpenWith({
  handler,
  mustMove,
  busy,
  turnedOn,
  error,
  enable,
}: {
  handler: NonNullable<Facts["handler"]>;
  /** This copy of ClueDiff must be moved first: why the handler is blocked. */
  mustMove: boolean;
  busy: Busy;
  turnedOn: boolean;
  error: ActionError;
  enable: () => void;
}) {
  const on = handler.kind === "enabled";
  return (
    <div className="use-with-agents-box" role="group" aria-labelledby="use-with-agents-open-with">
      <Heading
        id="use-with-agents-open-with"
        level={3}
        title="Open with → ClueDiff, in the ChatGPT app"
        pill={{ label: on ? "On" : "Off", on }}
      />
      <p>
        Right-click a changed file in Review and choose <strong>Open with → ClueDiff</strong> to see
        its diff. Works in every local project without Codex CLI, the plugin or the terminal command.
      </p>
      {/* There before Turn on is pressed, so screen readers hear the change; the button it replaces is gone. */}
      <span className="visually-hidden" role="status">
        {/* Said once the setting is saved, whether or not the re-read after it succeeds. */}
        {turnedOn ? "Open with → ClueDiff is on. Quit and reopen the ChatGPT app to see it." : ""}
      </span>
      {on ? (
        <p className="muted">Not in the menu yet? Quit and reopen the ChatGPT app.</p>
      ) : handler.kind === "blocked" ? (
        // Blocked because the app must be moved: an instruction, as in step 1.
        <p className={mustMove ? undefined : "ask-card-problem"}>{handler.error}</p>
      ) : null}
      <ActionProblem error={error} at="handler" />
      <div className="use-with-agents-row">
        <details>
          <summary>Details</summary>
          <div className="use-with-agents-more">
            <p>
              Adds one entry, <code>[desktop.custom_file_handlers.cluediff]</code>, to{" "}
              <code>~/.codex/config.toml</code>, pointing to the script inside this ClueDiff app.
              The rest of the file stays as it is. Then quit and reopen the ChatGPT app.
              If the ChatGPT app uses a different <code>CODEX_HOME</code>, this setting won't apply there.
            </p>
            {handler.kind === "available" && (
              <pre className="use-with-agents-code use-with-agents-line">{handler.launcher}</pre>
            )}
            <p>To turn it off: delete that entry and reopen the ChatGPT app.</p>
          </div>
        </details>
        {handler.kind === "available" && (
          <div className="ask-card-actions">
            <Button disabled={busy !== null} onClick={enable}>
              {busy === "handler" ? "Turning on…" : "Turn on"}
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}
