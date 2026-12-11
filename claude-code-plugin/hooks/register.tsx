import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { Shown } from '../types'

const followed = atom({ plugin: 'open-in-cluediff', key: 'followed' } as const, null)
const shown = atom({ plugin: 'open-in-cluediff', key: 'shown' } as const, null)

/** Git's own empty tree: what a worktree without commits is compared with. */
const EMPTY_TREE = '4b825dc642cb6eb9a060e54bf8d69288fbee4904'

/**
 * Runs a read-only git command; null when it fails. Without optional locks, so
 * it never makes one of Claude's own git commands fail on `index.lock`.
 */
async function git($: EngineInterface, cwd: string, args: string[]) {
  try {
    const argv = ['git', '--no-optional-locks', '-c', 'core.fsmonitor=false', ...args]
    const { exitCode, stdout } = await $.process.run(argv, { cwd })
    return exitCode === 0 ? stdout.replace(/\n$/, '') : null
  } catch {
    // The folder is gone, or git isn't installed.
    return null
  }
}

const lines = (text: string | null) => (text ? text.split('\n') : [])

/** The top folder of the worktree that holds `folder`. */
const topOf = ($: EngineInterface, folder: string) =>
  git($, folder, ['rev-parse', '--show-toplevel'])

/**
 * A worktree's changes since its branch split off from main, with uncommitted
 * and new files. `print` differs whenever a file or the last commit changed.
 */
async function look($: EngineInterface, path: string) {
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
    git($, path, ['diff', '--numstat', '--no-ext-diff', '--no-textconv', base]),
    git($, path, ['ls-files', '--others', '--exclude-standard']),
  ])
  return {
    name: branch ?? path.slice(path.lastIndexOf('/') + 1),
    files: lines(changed).length + lines(added).length,
    print: [head, changed, added].join('\0'),
  }
}

/** Looks at the worktree followed (at first the session's) and updates the button. */
async function refresh($: EngineInterface) {
  const path = (await read($, followed)) ?? (await topOf($, await $.session.cwd()))
  let next: Shown | null = null
  if (path !== null) {
    const { name, files } = await look($, path)
    if (files > 0) next = { path, name, files }
  }
  await update($, shown, () => next)
}

/** Follows a worktree; kept with the conversation, so a resumed session has it. */
const follow = ($: EngineInterface, path: string) =>
  update($, followed, () => path, { lasts: 'transcript' })

/** Whether a command names the folder, by its full path or a relative one. */
function names(command: string, path: string) {
  const folder = path.slice(path.lastIndexOf('/') + 1).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  return new RegExp(`(^|[\\s"'=/(])${folder}($|[\\s"'/;&|)])`).test(command)
}

/** The worktrees a shell command may change: the one it starts in and those it names. */
async function worktreesOf($: EngineInterface, command: string) {
  const cwd = await $.session.cwd()
  const here = await topOf($, cwd)
  if (here === null) return []
  const all = lines(await git($, cwd, ['worktree', 'list', '--porcelain']))
    .filter(line => line.startsWith('worktree '))
    .map(line => line.slice('worktree '.length))
  return [here, ...all.filter(path => path !== here && names(command, path))]
}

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
  on('session.start', async ($, e, next) => {
    await refresh($)
    return next(e)
  })

  // Edits made outside Claude, e.g. in the editor, show at the next prompt.
  on('prompt.submit', async ($, e, next) => {
    void refresh($)
    return next(e)
  })

  on('turn.complete', async ($, e, next) => {
    await refresh($)
    return next(e)
  })

  // These tools say which file they changed.
  on('tool.call', async ($, e, next) => {
    const ran = await next(e)
    if (e.tool !== 'Edit' && e.tool !== 'Write' && e.tool !== 'NotebookEdit') return ran
    if (ran.deny !== undefined || ran.isError) return ran
    const file = e.tool === 'NotebookEdit' ? e.notebook_path : e.file_path
    const path = await topOf($, file.slice(0, file.lastIndexOf('/')) || '/')
    if (path !== null) {
      await follow($, path)
      await refresh($)
    }
    return ran
  })

  // A shell command doesn't: compare the worktrees it may change, before and
  // after. Never all of them, as other sessions work in the others.
  on('tool.call', { tool: 'Bash' }, async ($, e, next) => {
    const paths = await worktreesOf($, e.command)
    const before = await Promise.all(paths.map(path => look($, path)))
    const ran = await next(e)
    if (ran.deny !== undefined || ran.isReadOnly) return ran
    const after = await Promise.all(paths.map(path => look($, path)))
    // Without changes left (e.g. main after a pull), it isn't where the work is.
    // Named ones come last and win over the one the command started in.
    const i = after.findLastIndex((now, n) => now.files > 0 && now.print !== before[n]?.print)
    const path = paths[i]
    if (path !== undefined) await follow($, path)
    await refresh($)
    return ran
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
