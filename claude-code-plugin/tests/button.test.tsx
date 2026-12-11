import { expect, test } from 'claude-code/testing'

const MAIN = '/dev/app'
const WORK = '/dev/app-work'

const BAND = {
  plugin: 'open-in-cluediff',
  component: 'AbovePrompt',
  requestId: 'band',
  surface: 'terminal',
  props: {
    hasSurvey: false,
    isCollapsed: false,
    isWorking: false,
    maxRows: 10,
    bodyColumns: 80,
    scroll: { offset: 0, bodyRows: 10 },
    view: {},
  },
} as const

/** Two worktrees; a test sets each one's changed files, and what cluediff answers. */
function world() {
  return {
    worktrees: [MAIN, WORK],
    changed: { [MAIN]: [], [WORK]: [] } as Record<string, string[]>,
    branch: { [MAIN]: 'main', [WORK]: 'feat/work' } as Record<string, string>,
    opened: [] as string[],
    cluediff: { exitCode: 0, stderr: '' },
    /** Holds a process back, when it returns a promise. */
    hold: undefined as undefined | ((e: any) => Promise<void> | undefined),
    /** The commits diffs were made against. */
    bases: [] as string[],
  }
}

function answer(w: ReturnType<typeof world>, argv: readonly string[], cwd: string) {
  const ok = (stdout: string) => ({ exitCode: 0, stdout, stderr: '', isStdoutTruncated: false, isStderrTruncated: false })
  const no = { ...ok(''), exitCode: 1 }
  if (argv[0] === 'cluediff') {
    w.opened.push(argv[1] ?? '')
    return { ...ok(''), ...w.cluediff }
  }
  const top = w.worktrees.find(path => cwd === path || cwd.startsWith(`${path}/`))
  if (top === undefined) return no
  const args = argv.slice(4) // git --no-optional-locks -c core.fsmonitor=false
  switch (args[0]) {
    case 'rev-parse':
      return ok(args[1] === '--show-toplevel' ? `${top}\n` : 'head\n')
    case 'symbolic-ref':
      return ok(`${w.branch[top]}\n`)
    case 'for-each-ref':
      return ok('refs/heads/main\nrefs/remotes/origin/main\n')
    case 'merge-base':
      return ok('fork\n')
    case 'diff':
      w.bases.push(args.at(-1) ?? '')
      return ok((w.changed[top] ?? []).map(file => `${file}\n`).join(''))
    case 'ls-files':
      return ok('')
    case 'worktree':
      return ok(w.worktrees.map(path => `worktree ${path}\nHEAD head\n\n`).join(''))
  }
  return no
}

/** A session in the main folder; `runs` is what a tool call does. */
async function start($: any, on: any, w: ReturnType<typeof world>, runs: () => unknown = () => ({ result: {} })) {
  const toasts: string[] = []
  on('process.run', async (_: any, e: any) => {
    await w.hold?.(e)
    return { value: answer(w, e.argv, e.init?.cwd ?? MAIN) }
  })
  on('session.cwd', () => ({ value: MAIN }))
  on('session.start', (_: any, e: any) => ({ cwd: e.cwd }))
  on('tool.call', () => runs())
  on('ui.toast', (_: any, e: any) => {
    toasts.push(e.text)
    return { value: undefined }
  })
  await $.session.start({ cwd: MAIN, surface: 'terminal', isInteractive: true })
  return toasts
}

/** The button is updated in the background: gives that time to finish. */
async function settle(ui: any) {
  for (let i = 0; i < 200; i++) await ui.find({ key: 'open' })
}

async function shownLabel($: any) {
  const ui = await $.ui.mount(BAND)
  await settle(ui)
  const label = (await ui.find({ key: 'open' }))?.text
  await ui.unmount()
  return label
}

test('no changes: no button', async ($, on) => {
  await start($, on, world())
  expect(await shownLabel($)).toBe(undefined)
})

test("before any edit: the session's folder, against its last commit on main", async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  await start($, on, w)
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
  expect(w.bases).toEqual(['head'])
})

test("an edit: the file's worktree, since it split off; a press opens it", async ($, on) => {
  const w = world()
  await start($, on, w)
  w.changed[WORK] = ['src/a.ts', 'src/b.ts']
  await $.tool.call({ tool: 'Edit', file_path: `${WORK}/src/a.ts`, old_string: 'a', new_string: 'b' })
  const ui = await $.ui.mount(BAND)
  await settle(ui)
  expect(w.bases.at(-1)).toBe('fork')
  expect((await ui.find({ key: 'open' }))?.text).toBe('Open in ClueDiff: feat/work · 2 files')
  await ui.press({ key: 'open' })
  expect(w.opened).toEqual([WORK])
  await ui.unmount()
})

test('an edit outside any repository changes nothing', async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  await start($, on, w)
  await $.tool.call({ tool: 'Write', file_path: '/tmp/note.md', content: '' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

test('a shell command that names a worktree with changes: that worktree', async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  await start($, on, w, () => {
    w.changed[WORK] = ['b.ts']
    return { result: {} }
  })
  await $.tool.call({ tool: 'Bash', command: 'cd ../app-work && make' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
})

test("another session's change in a worktree the command doesn't name: not followed", async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  await start($, on, w, () => {
    w.changed[WORK] = ['b.ts']
    return { result: {} }
  })
  await $.tool.call({ tool: 'Bash', command: 'make app-workshop' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

test('a read-only command, or one naming a worktree without changes: not followed', async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  let isReadOnly: true | undefined
  await start($, on, w, () => ({ result: {}, isReadOnly }))
  await $.tool.call({ tool: 'Bash', command: `make -C ${WORK}` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
  w.changed[WORK] = ['b.ts']
  isReadOnly = true
  await $.tool.call({ tool: 'Bash', command: `cat ${WORK}/b.ts` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

test('two worktrees with the same folder name: only by full path', async ($, on) => {
  const w = world()
  const other = '/other/app-work'
  w.worktrees.push(other)
  w.changed = { [MAIN]: ['a.ts'], [WORK]: ['b.ts'], [other]: ['c.ts'] }
  w.branch[other] = 'other'
  await start($, on, w)
  await $.tool.call({ tool: 'Bash', command: 'make -C ../app-work' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
  await $.tool.call({ tool: 'Bash', command: `make -C ${WORK}` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
})

test("the followed worktree is removed: back to the session's folder", async ($, on) => {
  const w = world()
  w.changed = { [MAIN]: ['a.ts'], [WORK]: ['b.ts'] }
  await start($, on, w)
  await $.tool.call({ tool: 'Write', file_path: `${WORK}/b.ts`, content: '' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
  w.worktrees = [MAIN]
  await $.tool.call({ tool: 'Bash', command: 'git worktree remove ../app-work' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

test("a slow git holds no tool up, and its old answer doesn't replace a newer one", async ($, on) => {
  const w = world()
  w.changed = { [MAIN]: ['a.ts'], [WORK]: ['b.ts'] }
  let release = () => {}
  const held = new Promise<void>(resolve => (release = resolve))
  w.hold = e => (e.argv.includes('diff') && e.init?.cwd === MAIN ? held : undefined)
  await start($, on, w)
  await $.tool.call({ tool: 'Write', file_path: `${WORK}/b.ts`, content: '' })
  release()
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
})

test('the changes are gone after a command: no button', async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  await start($, on, w, () => {
    w.changed[MAIN] = []
    return { result: {} }
  })
  await $.tool.call({ tool: 'Bash', command: 'git restore .' })
  expect(await shownLabel($)).toBe(undefined)
})

test('a long branch name is cut to fit', async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  w.branch[MAIN] = 'feat/'.padEnd(200, 'x')
  await start($, on, w)
  const label = await shownLabel($)
  expect(label.length).toBe(BAND.props.bodyColumns - 4)
  expect(label).toMatch(/x… · 1 file$/)
})

test("cluediff's message shows when it fails", async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  w.cluediff = { exitCode: 1, stderr: 'cluediff: no app\n' }
  const toasts = await start($, on, w)
  const ui = await $.ui.mount(BAND)
  await settle(ui)
  await ui.press({ key: 'open' })
  expect(toasts).toEqual(['cluediff: no app'])
  await ui.unmount()
})
