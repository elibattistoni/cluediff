import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ComparisonId, FileId, ListedPull, MenuItem, OpenedPath, PullId, RepoId, Side, WatchSignal } from "./types";

const invoke = vi.hoisted(() => vi.fn());
/** Stands in for Tauri's channel, which needs the app's IPC. */
const FakeChannel = vi.hoisted(
  () =>
    class<T> {
      constructor(readonly onmessage: (message: T) => void) {}
    },
);
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: FakeChannel }));
const close = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close }) }));

import { createTauriBackend } from "./tauri";

const repo = "repo-1" as RepoId;
const a: Side = { kind: "rev", rev: "main" };
const b: Side = { kind: "worktree", path: "/wt" };

describe("tauri backend: listCommits", () => {
  beforeEach(() => invoke.mockReset());

  it("passes the page as skip and limit, left out when not given", async () => {
    const backend = createTauriBackend();
    await backend.listCommits(repo, "main");
    await backend.listCommits(repo, "abc123", { skip: 200, limit: 200 });
    expect(invoke.mock.calls).toEqual([
      ["list_commits", { repo, rev: "main", skip: undefined, limit: undefined }],
      ["list_commits", { repo, rev: "abc123", skip: 200, limit: 200 }],
    ]);
  });
});

it("previews and opens a worktree only in the context of a repository id", async () => {
  invoke.mockReset();
  const backend = createTauriBackend();
  const path = "/work/feature";
  await backend.changeCount(repo, a, path);
  await backend.reviewWorktree(repo, path);
  expect(invoke.mock.calls).toEqual([
    ["change_count", { repo, a, path }],
    ["review_worktree", { repo, path }],
  ]);
});

describe("tauri backend: changedFiles", () => {
  beforeEach(() => invoke.mockReset());

  it("asks for no ignored names unless the caller does", async () => {
    const backend = createTauriBackend();
    await backend.changedFiles(repo, a, b);
    await backend.changedFiles(repo, a, b, {});
    await backend.changedFiles(repo, a, b, { showIgnored: false });
    for (const call of invoke.mock.calls) {
      expect(call).toEqual(["changed_files", { repo, a, b, showIgnored: false }]);
    }
    expect(invoke).toHaveBeenCalledTimes(3);
  });

  it("asks for them when the caller turns the option on", async () => {
    await createTauriBackend().changedFiles(repo, a, b, { showIgnored: true });
    expect(invoke).toHaveBeenCalledWith("changed_files", { repo, a, b, showIgnored: true });
  });
});

describe("tauri backend: askWhy", () => {
  beforeEach(() => invoke.mockReset());

  it("sends the names and numbers of the lines, never their text", async () => {
    const backend = createTauriBackend();
    const comparison = "comparison-3" as ComparisonId;
    const file = "src/a.ts" as FileId;
    await backend.askWhy(comparison, file, { side: "b", firstLine: 2, lastLine: 5 }, "Why?", 7, "codex");
    await backend.stopAsk(7);
    expect(invoke.mock.calls).toEqual([
      [
        "ask_why",
        {
          comparison,
          file,
          side: "b",
          firstLine: 2,
          lastLine: 5,
          question: "Why?",
          agent: "codex",
          ticket: 7,
        },
      ],
      ["stop_ask", { ticket: 7 }],
    ]);
  });

  it("asks whether a comparison is still kept", async () => {
    await createTauriBackend().comparisonKept("comparison-3" as ComparisonId);
    expect(invoke.mock.calls).toEqual([["comparison_kept", { comparison: "comparison-3" }]]);
  });

  it("asks which agents are installed, and keeps the choice", async () => {
    const backend = createTauriBackend();
    await backend.askAgents();
    await backend.chooseAskAgent("codex");
    expect(invoke.mock.calls).toEqual([["ask_agents"], ["choose_ask_agent", { agent: "codex" }]]);
  });
});

describe("tauri backend: listenOpens", () => {
  beforeEach(() => invoke.mockReset());

  it("passes a channel whose paths reach the page until stopped", async () => {
    const heard: OpenedPath[] = [];
    const stop = await createTauriBackend().listenOpens((opened) => heard.push(opened));
    expect(invoke).toHaveBeenCalledTimes(1);
    const [command, args] = invoke.mock.calls[0];
    expect(command).toBe("listen_opens");
    const channel = args.onOpen as InstanceType<typeof FakeChannel<OpenedPath>>;
    const opened: OpenedPath = { kind: "failed", error: "/x: not in a git repository" };
    channel.onmessage(opened);
    stop();
    channel.onmessage(opened);
    expect(heard).toEqual([opened]);
  });
});

describe("tauri backend: use with Claude Code", () => {
  beforeEach(() => invoke.mockReset());

  it("passes a channel whose menu items reach the page until stopped", async () => {
    const heard: MenuItem[] = [];
    const stop = await createTauriBackend().listenMenu((item) => heard.push(item));
    const [command, args] = invoke.mock.calls[0];
    expect(command).toBe("listen_menu");
    const channel = args.onItem as InstanceType<typeof FakeChannel<MenuItem>>;
    channel.onmessage("useWithAgents");
    stop();
    channel.onmessage("useWithAgents");
    expect(heard).toEqual(["useWithAgents"]);
  });

  it("the page chooses only the agent, never a command or path", async () => {
    const backend = createTauriBackend();
    await backend.useWithAgents();
    await backend.pluginStatus("codex");
    await backend.installCommand();
    await backend.removeCommand();
    await backend.installPlugin("claude");
    await backend.installPlugin("codex");
    await backend.enableCodexHandler();
    await backend.openGuide("claude-code");
    expect(invoke.mock.calls).toEqual([
      ["use_with_agents"],
      ["plugin_status", { agent: "codex" }],
      ["install_command"],
      ["remove_command"],
      ["install_plugin", { agent: "claude" }],
      ["install_plugin", { agent: "codex" }],
      ["enable_codex_handler"],
      ["open_guide", { section: "claude-code" }],
    ]);
  });
});

describe("tauri backend: pull requests", () => {
  beforeEach(() => invoke.mockReset());

  it("names the tab, the repository listed and a number, never an address", async () => {
    const backend = createTauriBackend();
    await backend.pullRequests(repo, "closed");
    const pull = { number: 42, ends: { base: "c3d4", head: "a1b2" }, version: 1 };
    // Only that, also when the page has the whole row.
    await backend.pullCommits(repo, "octo/app", { ...pull, title: "Fix login", body: "Why." } as ListedPull);
    await backend.pullFiles(repo, "pull-1" as PullId, null);
    await backend.openPullRequest(repo, "octo/app", 42);
    expect(invoke.mock.calls).toEqual([
      ["pull_requests", { repo, which: "closed" }],
      ["pull_commits", { repo, github: "octo/app", pull }],
      ["pull_files", { repo, pull: "pull-1", commit: null }],
      ["open_pull_request", { repo, github: "octo/app", number: 42 }],
    ]);
  });
});

describe("tauri backend: watch", () => {
  beforeEach(() => invoke.mockReset());

  it("passes the sides and a channel whose signals reach the page until stopped", async () => {
    const heard: WatchSignal[] = [];
    const stop = await createTauriBackend().watch(repo, [a, b], (signal) => heard.push(signal));
    expect(invoke).toHaveBeenCalledTimes(1);
    const [command, args] = invoke.mock.calls[0];
    expect(command).toBe("watch_sides");
    expect(args).toMatchObject({ repo, sides: [a, b] });
    const channel = args.onChange as InstanceType<typeof FakeChannel<WatchSignal>>;
    channel.onmessage({ kind: "changed" });
    stop();
    channel.onmessage({ kind: "changed" });
    expect(heard).toEqual([{ kind: "changed" }]);
  });

  it("numbers each watch higher than the last, also when the clock goes back", async () => {
    vi.useFakeTimers();
    try {
      const orders = () => invoke.mock.calls.map(([, args]) => args.order as number);
      const watch = (backend = createTauriBackend()) => backend.watch(repo, [b], () => {});
      // Later than any number an earlier test took from the real clock.
      const now = Date.UTC(2100, 0, 1);
      vi.setSystemTime(now);
      await watch();
      await watch();
      vi.setSystemTime(now - 60_000);
      await watch();
      expect(orders()).toEqual([now, now + 1, now + 2]);
      // The page loaded again starts from the clock.
      vi.resetModules();
      vi.setSystemTime(now + 60_000);
      await watch((await import("./tauri")).createTauriBackend());
      expect(orders()[3]).toBe(now + 60_000);
    } finally {
      vi.useRealTimers();
    }
  });

  // An old page's call may still be on its way to Rust: the new page's must win.
  it("numbers a reloaded page's watches after the old page's, also when the clock went back", async () => {
    const stored = new Map<string, string>();
    vi.stubGlobal("sessionStorage", {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => void stored.set(key, value),
    });
    vi.useFakeTimers();
    try {
      const load = async () => {
        vi.resetModules();
        return (await import("./tauri")).createTauriBackend();
      };
      const now = Date.UTC(2200, 0, 1);
      vi.setSystemTime(now);
      await (await load()).watch(repo, [b], () => {});
      vi.setSystemTime(now - 60_000);
      await (await load()).watch(repo, [b], () => {});
      expect(invoke.mock.calls.map(([, args]) => args.order)).toEqual([now, now + 1]);
    } finally {
      vi.useRealTimers();
      vi.unstubAllGlobals();
    }
  });

  it("rejects when nothing can be watched", async () => {
    invoke.mockRejectedValueOnce("couldn't watch /wt: too many folders");
    await expect(createTauriBackend().watch(repo, [b], () => {})).rejects.toBe(
      "couldn't watch /wt: too many folders",
    );
  });
});

describe("tauri backend: repo tabs", () => {
  beforeEach(() => invoke.mockReset());

  it("asks for the open tabs, and names a tab by its id only", async () => {
    const backend = createTauriBackend();
    await backend.openRepos();
    await backend.showRepo(repo);
    await backend.closeRepo(repo);
    expect(invoke.mock.calls).toEqual([["open_repos"], ["show_repo", { repo }], ["close_repo", { repo }]]);
  });

  it("closes the window through Tauri's window API (⌘W with no tab open)", async () => {
    await createTauriBackend().closeWindow();
    expect(close).toHaveBeenCalledTimes(1);
    expect(invoke).not.toHaveBeenCalled();
  });
});
