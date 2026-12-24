import { Channel, invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AskAgents,
  AskAnswer,
  Backend,
  Branch,
  BranchBase,
  ChangedFiles,
  Commit,
  FileContent,
  FileContents,
  FolderListing,
  FolderState,
  LineCounts,
  MenuItem,
  MergedBranch,
  OpenedPath,
  OpenRepos,
  PickedRepo,
  PullCommits,
  PullRequests,
  GitInfo,
  PluginStatus,
  UseWithAgents,
  WatchSignal,
  Worktree,
} from "./types";

/**
 * Each watch is numbered higher than the last, so that Rust can drop a call
 * that starts after a newer one. The window's session storage carries the
 * last number to a page loaded again, whatever the clock did meanwhile (the
 * old page's call may still be on its way); without it, the clock alone.
 */
const WATCH_ORDER_KEY = "cluediff.watchOrder";
let watchOrder = 0;

function nextWatchOrder(): number {
  try {
    watchOrder = Math.max(watchOrder, Number(sessionStorage.getItem(WATCH_ORDER_KEY)) || 0);
  } catch {
    // No storage: the number kept here and the clock.
  }
  watchOrder = Math.max(Date.now(), watchOrder + 1);
  try {
    sessionStorage.setItem(WATCH_ORDER_KEY, String(watchOrder));
  } catch {
    // As above.
  }
  return watchOrder;
}

/**
 * Backend for the desktop app: each method calls one Rust command.
 * Tauri maps the camelCase argument names to the commands' snake_case ones.
 */
export function createTauriBackend(): Backend {
  return {
    kind: "tauri",
    pickRepo: () => invoke<PickedRepo | null>("pick_repo"),
    openRepos: () => invoke<OpenRepos>("open_repos"),
    closeRepo: (repo) => invoke<void>("close_repo", { repo }),
    showRepo: (repo) => invoke<void>("show_repo", { repo }),
    listenOpens: async (onOpen) => {
      // Rust holds the channel until the next listener replaces this one.
      let listening = true;
      const channel = new Channel<OpenedPath>((opened) => {
        if (listening) onOpen(opened);
      });
      await invoke<void>("listen_opens", { onOpen: channel });
      return () => {
        listening = false;
      };
    },
    listenMenu: async (onItem) => {
      // As `listenOpens`.
      let listening = true;
      const channel = new Channel<MenuItem>((item) => {
        if (listening) onItem(item);
      });
      await invoke<void>("listen_menu", { onItem: channel });
      return () => {
        listening = false;
      };
    },
    openGuide: (section) => invoke<void>("open_guide", { section }),
    useWithAgents: () => invoke<UseWithAgents>("use_with_agents"),
    pluginStatus: (agent) => invoke<PluginStatus>("plugin_status", { agent }),
    installCommand: () => invoke<void>("install_command"),
    removeCommand: () => invoke<void>("remove_command"),
    installPlugin: (agent) => invoke<void>("install_plugin", { agent }),
    enableCodexHandler: () => invoke<void>("enable_codex_handler"),
    closeWindow: () => getCurrentWindow().close(),
    gitInfo: () => invoke<GitInfo>("git_info"),
    chooseGit: () => invoke<GitInfo | null>("choose_git"),
    useAutomaticGit: () => invoke<GitInfo>("use_automatic_git"),
    listBranches: (repo) => invoke<Branch[]>("list_branches", { repo }),
    listCommits: (repo, rev, page) =>
      invoke<Commit[]>("list_commits", { repo, rev, skip: page?.skip, limit: page?.limit }),
    branchBase: (repo, rev, base) => invoke<BranchBase | null>("branch_base", { repo, rev, base }),
    mergedBranches: (repo) => invoke<MergedBranch[]>("merged_branches", { repo }),
    listWorktrees: (repo) => invoke<Worktree[]>("list_worktrees", { repo }),
    folderState: (repo) => invoke<FolderState>("folder_state", { repo }),
    reviewWorktree: (repo, path) => invoke<PickedRepo>("review_worktree", { repo, path }),
    changeCount: (repo, a, path) => invoke<number>("change_count", { repo, a, path }),
    changedFiles: (repo, a, b, options) =>
      invoke<ChangedFiles>("changed_files", {
        repo,
        a,
        b,
        showIgnored: options?.showIgnored ?? false,
      }),
    fileContents: (comparison, file) =>
      invoke<FileContents>("file_contents", { comparison, file }),
    lineCounts: (comparison, files) =>
      invoke<(LineCounts | null)[]>("line_counts", { comparison, files }),
    folderEntries: (comparison, folders) =>
      invoke<FolderListing[]>("folder_entries", { comparison, folders }),
    unchangedFile: (comparison, file) =>
      invoke<FileContent>("unchanged_file", { comparison, file }),
    comparisonKept: (comparison) => invoke<boolean>("comparison_kept", { comparison }),
    askAgents: () => invoke<AskAgents>("ask_agents"),
    chooseAskAgent: (agent) => invoke<void>("choose_ask_agent", { agent }),
    askWhy: (comparison, file, lines, question, ticket, agent) =>
      invoke<AskAnswer>("ask_why", {
        comparison,
        file,
        side: lines.side,
        firstLine: lines.firstLine,
        lastLine: lines.lastLine,
        question,
        agent,
        ticket,
      }),
    stopAsk: (ticket) => invoke<void>("stop_ask", { ticket }),
    pullRequests: (repo, which) => invoke<PullRequests>("pull_requests", { repo, which }),
    pullCommits: (repo, github, { number, ends, version }) =>
      invoke<PullCommits>("pull_commits", { repo, github, pull: { number, ends, version } }),
    pullFiles: (repo, pull, commit) => invoke<ChangedFiles>("pull_files", { repo, pull, commit }),
    openPullRequest: (repo, github, number) => invoke<void>("open_pull_request", { repo, github, number }),
    watch: async (repo, sides, onSignal) => {
      // Rust holds the channel until the next watch replaces this one: the
      // returned function only stops passing its messages on.
      let listening = true;
      const onChange = new Channel<WatchSignal>((signal) => {
        if (listening) onSignal(signal);
      });
      await invoke<void>("watch_sides", { repo, sides, order: nextWatchOrder(), onChange });
      return () => {
        listening = false;
      };
    },
  };
}
