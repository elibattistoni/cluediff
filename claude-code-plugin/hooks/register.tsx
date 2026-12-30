import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { Shown } from '../types'

const followed = atom({ plugin: 'open-in-cluediff', key: 'followed' } as const, null)
const shown = atom({ plugin: 'open-in-cluediff', key: 'shown' } as const, null)

/** Git's own empty tree: what a worktree without commits is compared with. */
const EMPTY_TREE = '4b825dc642cb6eb9a060e54bf8d69288fbee4904'

/**
 * Runs a read-only git command; null when it fails or takes too long (later
 * updates wait for it). Without optional locks, so it never makes one of
 * Claude's own git commands fail on `index.lock`, and without hooks or the
 * downloads of a partial clone. With `whole`, an answer that was cut is null too.
 */
async function git($: EngineInterface, cwd: string, args: string[], { whole = false } = {}) {
  try {
    const argv = [
      'git', '--no-optional-locks', '-c', 'core.fsmonitor=false', '-c', 'core.hooksPath=/dev/null',
      ...args,
    ]
    const env = { GIT_NO_LAZY_FETCH: '1' }
    const { exitCode, stdout, isStdoutTruncated } =
      await $.process.run(argv, { cwd, env, timeoutMs: 5000 })
    if (whole && isStdoutTruncated) return null
    return exitCode === 0 ? stdout.replace(/\n$/, '') : null
  } catch {
    // The folder is gone, git isn't installed, or it took too long.
    return null
  }
}

const lines = (text: string | null) => (text ? text.split('\n') : [])

/** The top folder of the worktree that holds `folder`; none inside a bare repository. */
const topOf = ($: EngineInterface, folder: string) =>
  git($, folder, ['-c', 'safe.bareRepository=explicit', 'rev-parse', '--show-toplevel'])

/**
 * Whether a repository's own git config sets no filters or hooks. The user's
 * (e.g. Git LFS) don't count.
 */
async function isPlain($: EngineInterface, path: string) {
  const args = ['config', '--list', '--show-scope', '--includes', '--name-only']
  const config = await git($, path, args, { whole: true })
  return config !== null && !/^(local|worktree)\s+(filter|hook)\./m.test(config)
}

/** The last part of a path. */
const nameOf = (path: string) => path.slice(path.lastIndexOf('/') + 1)

/** The session repository's worktrees, as git lists them. */
async function worktrees($: EngineInterface) {
  const listed = await git($, await $.session.cwd(), ['worktree', 'list', '--porcelain'])
  if (listed === null) return null
  return lines(listed)
    .filter(line => line.startsWith('worktree '))
    .map(line => line.slice('worktree '.length))
}

/**
 * Whether a shell command names a folder: as a whole part of a path, quoted or
 * with its spaces escaped (`../app\ work`).
 */
function names(command: string, folder: string) {
  const name = folder.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const words = command.replace(/\\(\s)/g, '$1')
  return new RegExp(`(^|[\\s/'"=])${name}($|[\\s/'";&|)])`).test(words)
}

/** A folder after `cd` or `git -C`, with its quotes and escapes. */
const FOLDER =
  /(?:^|[\s;&|(])(cd|git(?:\s+(?:-c\s+\S+|--[\w-]+(?:=\S+)?))*\s+-C)\s+((?:"[^"]*"|'[^']*'|\\.|[^\s;&|()'"\\])+)/g

/**
 * The last five folders a shell command names, the last one first: `cd <folder>`
 * and `git -C <folder>`, a relative one from the last `cd` before it, or from `cwd`,
 * where the command started. Only `~` and `$HOME` are filled in: a folder that
 * needs the shell to know it (another variable, `$(...)`) is left out. Reads the
 * text, not the shell's syntax: a `cd` inside a quoted message counts too.
 */
function foldersIn(command: string, cwd: string, home: string | undefined) {
  const found: string[] = []
  let from: string | null = cwd
  for (const [, verb, word] of command.matchAll(FOLDER)) {
    const path = word!
      .replace(/^~(?=\/|$)/, '$HOME')
      .replace(/"([^"]*)"|'([^']*)'|\\(.)/g, (_, double, single, escaped) => double ?? single ?? escaped)
      .replace(/^\$(HOME(?=\/|$)|\{HOME\})/, () => home ?? '$HOME')
    let folder: string | null = null
    if (!/[$`]/.test(path)) {
      if (path.startsWith('/')) folder = path
      else if (from !== null) folder = `${from}/${path}`
    }
    if (folder !== null) found.push(folder)
    if (verb === 'cd') from = folder
  }
  return [...new Set(found.reverse())].slice(0, 5)
}

/** The worktrees at the last check: what's new after a shell command. */
let known: string[] | null = null
let listed: Promise<unknown> = Promise.resolve()

/**
 * Takes the worktrees again; resolves to the new ones since `since` (by default
 * the last check), none at the first check. Reads them at once, not when the
 * button's queue gets there: a slow check queued earlier would read them after
 * a later command, and take its worktree as already known. The answers apply in
 * the order they were asked.
 */
function newWorktrees($: EngineInterface, since?: string[] | null) {
  const reading = worktrees($).catch(() => null)
  const found = listed.then(async () => {
    const before = since === undefined ? known : since
    const now = await reading
    if (now !== null) known = now
    // Another main worktree, git's first: the session moved to another
    // repository, whose worktrees aren't new.
    if (before === null || now === null || before[0] !== now[0]) return []
    return now.filter(path => !before.includes(path))
  })
  listed = found.catch(() => {})
  return found
}

/**
 * A worktree's changes since its branch split off from main, with uncommitted
 * and new files; null without any.
 */
async function look($: EngineInterface, path: string): Promise<Shown | null> {
  const [head, branch, trunks] = await Promise.all([
    git($, path, ['rev-parse', '--verify', '--quiet', 'HEAD']),
    git($, path, ['symbolic-ref', '--quiet', '--short', 'HEAD']),
    git($, path, [
      'for-each-ref', '--format=%(refname)',
      'refs/heads/main', 'refs/heads/master',
      'refs/remotes/origin/main', 'refs/remotes/origin/master',
    ]),
  ])
  let base = head ?? EMPTY_TREE
  if (head !== null && branch !== 'main' && branch !== 'master' && trunks) {
    // With several trunks, git answers the newest commit shared with any of
    // them: the local main is often behind origin's.
    base = (await git($, path, ['merge-base', 'HEAD', ...lines(trunks)])) ?? head
  }
  const [changed, added] = await Promise.all([
    // A submodule counts when its commit changed, as in the app.
    git($, path, [
      'diff', '--name-only', '--no-ext-diff', '--no-textconv', '--ignore-submodules=dirty', base,
    ]),
    git($, path, ['ls-files', '--others', '--exclude-standard']),
  ])
  const files = lines(changed).length + lines(added).length
  return files > 0 ? { path, name: branch ?? nameOf(path), files } : null
}

/**
 * What the button shows: the followed worktree, or the session's when there is
 * none or it's gone (e.g. removed after a merge).
 */
async function toShow($: EngineInterface): Promise<Shown | null> {
  const saved = await read($, followed)
  const path =
    (saved === null ? null : await topOf($, saved)) ?? (await topOf($, await $.session.cwd()))
  return path === null ? null : look($, path)
}

/**
 * The first of these folders that is in a worktree with changes. Skips a
 * repository with filters or hooks of its own.
 */
async function firstChanged($: EngineInterface, folders: string[]) {
  for (const folder of folders) {
    const path = await topOf($, folder)
    const found = path !== null && (await isPlain($, path)) ? await look($, path) : null
    if (found !== null) return found
  }
  return null
}

/** Kept with the conversation, so a resumed session has it. */
const follow = ($: EngineInterface, path: string) =>
  update($, followed, () => path, { lasts: 'transcript' })

let asked = 0
let queue = Promise.resolve()

/**
 * Updates the button, first following the worktree `find` answers. When there
 * would be no button, follows the first of the folders `others` answers that has
 * changes. Runs in the background, so no tool waits for git, and one at a time,
 * so an older answer never replaces a newer one.
 */
function refresh(
  $: EngineInterface,
  find?: () => Promise<string | null>,
  others?: () => Promise<string[]>,
) {
  asked += 1
  const mine = asked
  queue = queue
    .then(async () => {
      const path = find ? await find() : null
      if (path !== null) await follow($, path)
      // With another one waiting, that one shows the result; it doesn't know
      // the other folders of this one.
      if (mine !== asked && !others) return
      let next = await toShow($)
      if (next === null && others) {
        next = await firstChanged($, await others())
        if (next !== null) await follow($, next.path)
      }
      if (mine === asked) await update($, shown, () => next)
    })
    .catch(() => {})
}

/** Notes the worktrees there are now, so a later shell command sees what it added. */
function recount($: EngineInterface) {
  const found = newWorktrees($)
  refresh($, async () => {
    await found
    return null
  })
}

/**
 * After a shell command: follows a worktree it made, one that's new since
 * `before` (the worktrees known when the command started) and that it names
 * (e.g. `git worktree add ../app-work`). Comparing with `before`, a check that
 * finishes during the command can't take its worktree as already known.
 *
 * Another session's new worktree isn't named in this session's command, so it
 * doesn't take the button; when two new ones match (the same folder name in two
 * places), neither does. The match is by folder name alone: another session's
 * new worktree with the name of one this command uses, made in the same
 * seconds, would still take it.
 *
 * When there would be no button, follows a folder the command names, in any
 * repository, or else `cwd`, the folder it started in. A button with changes
 * never moves for these: the command may only pass through them. One that isn't
 * read-only, run in another session's worktree (e.g. its tests), can show that.
 */
function ran(
  $: EngineInterface,
  command: string,
  before: string[] | null,
  cwd: Promise<string | null>,
) {
  // Before the first check has answered (a command at once after the session
  // starts), against that check, which still applies first.
  const found = newWorktrees($, before ?? undefined)
  refresh(
    $,
    async () => {
      const made = (await found).filter(path => names(command, nameOf(path)))
      return made.length === 1 ? made[0]! : null
    },
    async () => {
      const from = await cwd
      if (from === null) return []
      // First the one the button shows: the command may have moved the session.
      const now = await read($, shown)
      const named = foldersIn(command, from, await $.env.get('HOME'))
      return [...(now === null ? [] : [now.path]), ...named, from]
    },
  )
}

/** After an edit: follows the file's worktree. */
const edited = ($: EngineInterface, file: string) =>
  refresh($, () => topOf($, file.slice(0, file.lastIndexOf('/')) || '/'))

/** The branch name, cut to leave room for the rest of the button. */
function label({ name, files }: Shown, columns: number) {
  const before = 'Open in ClueDiff: '
  const after = ` · ${files} ${files === 1 ? 'file' : 'files'}`
  // 4 for the "[ ]" around it.
  const room = Math.max(8, columns - before.length - after.length - 4)
  const short = name.length > room ? `${name.slice(0, room - 1)}…` : name
  return before + short + after
}

async function open($: EngineInterface, path: string) {
  let problem: string | null = null
  try {
    const { exitCode, stderr } = await $.process.run(['cluediff', path])
    if (exitCode !== 0) problem = stderr.trim() || `cluediff failed (${exitCode})`
  } catch {
    problem = "Couldn't run cluediff: is the command installed?"
  }
  if (problem !== null) $.ui.toast(problem)
}

export const register: Register = on => {
  on('session.start', ($, e, next) => {
    recount($)
    return next(e)
  })

  // Edits made outside Claude, e.g. in the editor, show at the next prompt.
  on('prompt.submit', ($, e, next) => {
    recount($)
    return next(e)
  })

  on('turn.complete', ($, e, next) => {
    recount($)
    return next(e)
  })

  // One hook per tool: one that may match any tool turns features of others
  // off, e.g. a web search's move to the background.
  on('tool.call', { tool: 'Edit' }, async ($, e, next) => {
    const ran = await next(e)
    if (ran.deny === undefined && !ran.isError) edited($, e.file_path)
    return ran
  })

  on('tool.call', { tool: 'Write' }, async ($, e, next) => {
    const ran = await next(e)
    if (ran.deny === undefined && !ran.isError) edited($, e.file_path)
    return ran
  })

  on('tool.call', { tool: 'NotebookEdit' }, async ($, e, next) => {
    const ran = await next(e)
    if (ran.deny === undefined && !ran.isError) edited($, e.notebook_path)
    return ran
  })

  // A shell command doesn't say what it changed: it updates the count, and
  // follows a worktree it made or, without a button, a folder it names. One that
  // failed may have changed files before that.
  on('tool.call', { tool: 'Bash' }, async ($, e, next) => {
    const before = known
    // Asked before the command, which may move the session with a `cd`.
    const cwd = $.session.cwd().catch(() => null)
    const result = await next(e)
    if (result.deny === undefined && !result.isReadOnly) ran($, e.command, before, cwd)
    return result
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    const worktree = await read($, shown)
    if (worktree === null || e.props.hasSurvey) return next(e)
    const { Box, Button } = $.ui.resolve(e)
    return (
      <Box>
        <Button
          key="open"
          label={label(worktree, e.props.bodyColumns)}
          autoFocus
          onPress={() => open($, worktree.path)}
        />
      </Box>
    )
  })
}
