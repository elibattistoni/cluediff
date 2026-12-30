import { expect, test } from 'claude-code/testing'

const MAIN = '/dev/app'
const WORK = '/dev/app-work'
/** Another repository, and one whose path has a space. */
const OTHER = '/home/me/other'
const SPACED = '/dev/my repo'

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
    /** The session's folder. */
    cwd: MAIN,
    /** Other repositories' worktrees: not in the session repository's list. */
    others: [OTHER, SPACED],
    changed: { [MAIN]: [], [WORK]: [] } as Record<string, string[]>,
    branch: { [MAIN]: 'main', [WORK]: 'feat/work', [OTHER]: 'rounds', [SPACED]: 'spaced' } as Record<string, string>,
    opened: [] as string[],
    cluediff: { exitCode: 0, stderr: '' },
    /** Holds a process back, when it returns a promise. */
    hold: undefined as undefined | ((e: any) => Promise<void> | undefined),
    /** Lines a worktree's own git config adds to `git config --list`. */
    config: {} as Record<string, string>,
    /** The git command whose answer is cut. */
    cut: undefined as undefined | string,
    /** The git commands that ran, with their options. */
    ran: [] as { argv: readonly string[]; env?: Record<string, string> }[],
    /** The commits diffs were made against. */
    bases: [] as string[],
  }
}

/** A folder without its `..`, as the system resolves it. */
function resolved(path: string) {
  const parts: string[] = []
  for (const part of path.split('/')) {
    if (part === '..') parts.pop()
    else if (part !== '' && part !== '.') parts.push(part)
  }
  return `/${parts.join('/')}`
}

function answer(w: ReturnType<typeof world>, argv: readonly string[], cwd: string) {
  const ok = (stdout: string) => ({ exitCode: 0, stdout, stderr: '', isStdoutTruncated: false, isStderrTruncated: false })
  const no = { ...ok(''), exitCode: 1 }
  if (argv[0] === 'cluediff') {
    w.opened.push(argv[1] ?? '')
    return { ...ok(''), ...w.cluediff }
  }
  const folder = resolved(cwd)
  const top = [...w.worktrees, ...w.others].find(path => folder === path || folder.startsWith(`${path}/`))
  if (top === undefined) return no
  const args = argv.slice(2) // git --no-optional-locks
  while (args[0] === '-c') args.splice(0, 2)
  switch (args[0]) {
    case 'worktree':
      return ok((w.others.includes(top) ? w.others : w.worktrees).map(path => `worktree ${path}\nHEAD head\n\n`).join(''))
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
    case 'config':
      return ok(`global\tfilter.lfs.clean\nlocal\tcore.bare\n${w.config[top] ?? ''}`)
    case 'ls-files':
      return ok('')
  }
  return no
}

/** A session in the main folder; `runs` is what a tool call does. */
async function start($: any, on: any, w: ReturnType<typeof world>, runs: () => unknown = () => ({ result: {} })) {
  const toasts: string[] = []
  on('process.run', async (_: any, e: any) => {
    await w.hold?.(e)
    if (e.argv[0] === 'git') w.ran.push({ argv: e.argv, env: e.init?.env })
    const value = answer(w, e.argv, e.init?.cwd ?? MAIN)
    return { value: { ...value, isStdoutTruncated: w.cut !== undefined && e.argv.includes(w.cut) } }
  })
  on('session.cwd', () => ({ value: w.cwd }))
  on('env.get', (_: any, e: any) => ({ value: e.name === 'HOME' ? '/home/me' : undefined }))
  on('session.start', (_: any, e: any) => ({ cwd: e.cwd }))
  on('prompt.submit', (_: any, e: any) => ({ text: e.text }))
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

test("a shell command doesn't move the button, even one that names a worktree with changes", async ($, on) => {
  const w = world()
  w.changed = { [MAIN]: ['a.ts'], [WORK]: ['b.ts'] }
  await start($, on, w)
  await $.tool.call({ tool: 'Bash', command: `git -C ${WORK} status` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

test('a shell command updates the count, also when it fails', async ($, on) => {
  const w = world()
  w.changed[MAIN] = ['a.ts']
  await start($, on, w, () => {
    w.changed[MAIN] = ['a.ts', 'b.ts']
    return { result: 'exit 1', isError: true, text: 'exit 1' }
  })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
  await $.tool.call({ tool: 'Bash', command: 'make' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 2 files')
})

test('a shell command that makes a worktree: the button follows it, and later commands update its count', async ($, on) => {
  const w = world()
  w.worktrees = [MAIN]
  let step = 0
  await start($, on, w, () => {
    step += 1
    if (step === 1) {
      w.worktrees = [MAIN, WORK]
      w.changed[WORK] = ['a.ts']
    } else {
      w.changed[WORK] = ['a.ts', 'b.ts']
    }
    return { result: {} }
  })
  expect(await shownLabel($)).toBe(undefined)
  await $.tool.call({ tool: 'Bash', command: 'git worktree add --no-track -b feat/work ../app-work origin/main' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
  await $.tool.call({ tool: 'Bash', command: `cd ${WORK} && sed -i '' s/a/b/ b.ts` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 2 files')
})

test("a new worktree the command doesn't name, e.g. another session's: the button stays", async ($, on) => {
  const w = world()
  w.worktrees = [MAIN]
  w.changed[MAIN] = ['a.ts']
  await start($, on, w, () => {
    w.worktrees = [MAIN, WORK]
    w.changed[WORK] = ['b.ts']
    return { result: {} }
  })
  await $.tool.call({ tool: 'Bash', command: 'git worktree add ../app-work-other' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

test("a slow check queued before a shell command doesn't take the worktree it made as known", async ($, on) => {
  const w = world()
  w.worktrees = [MAIN]
  w.changed[MAIN] = ['a.ts']
  let release = () => {}
  const held = new Promise<void>(resolve => (release = resolve))
  w.hold = e => (e.argv.includes('diff') && e.init?.cwd === MAIN ? held : undefined)
  await start($, on, w, () => {
    w.worktrees = [MAIN, WORK]
    w.changed[WORK] = ['b.ts']
    return { result: {} }
  })
  await $.prompt.submit({ text: 'make a worktree' })
  await $.tool.call({ tool: 'Bash', command: 'git worktree add -b feat/work ../app-work origin/main' })
  release()
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
})

test("a worktree check that reads after a shell command doesn't take the worktree it made as known", async ($, on) => {
  const w = world()
  w.worktrees = [MAIN]
  w.changed[MAIN] = ['a.ts']
  let listings = 0
  let release = () => {}
  const held = new Promise<void>(resolve => (release = resolve))
  // The prompt's check (the second listing) reads only after the command ran.
  w.hold = e => (e.argv.includes('worktree') && ++listings === 2 ? held : undefined)
  await start($, on, w, () => {
    w.worktrees = [MAIN, WORK]
    w.changed[WORK] = ['b.ts']
    return { result: {} }
  })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
  await $.prompt.submit({ text: 'make a worktree' })
  await $.tool.call({ tool: 'Bash', command: 'git worktree add -b feat/work ../app-work origin/main' })
  release()
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
})

test('two new worktrees with the folder name the command names: the button stays', async ($, on) => {
  const w = world()
  const OTHER = '/elsewhere/app-work'
  w.worktrees = [MAIN]
  w.changed[MAIN] = ['a.ts']
  w.branch[OTHER] = 'feat/other-session'
  await start($, on, w, () => {
    w.worktrees = [MAIN, WORK, OTHER]
    w.changed[WORK] = ['b.ts']
    w.changed[OTHER] = ['c.ts']
    return { result: {} }
  })
  await $.tool.call({ tool: 'Bash', command: 'git worktree add -b feat/work ../app-work origin/main' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

for (const command of ["git worktree add -b feat/spaced '../app work'", 'git worktree add -b feat/spaced ../app\\ work']) {
  test(`a folder name with a space, quoted or escaped: the button follows it (${command})`, async ($, on) => {
    const w = world()
    const SPACED = '/dev/app work'
    w.worktrees = [MAIN]
    w.branch[SPACED] = 'feat/spaced'
    await start($, on, w, () => {
      w.worktrees = [MAIN, SPACED]
      w.changed[SPACED] = ['a.ts']
      return { result: {} }
    })
    await $.tool.call({ tool: 'Bash', command })
    expect(await shownLabel($)).toBe('Open in ClueDiff: feat/spaced · 1 file')
  })
}

test("a worktree that was already there isn't followed, though a command names it", async ($, on) => {
  const w = world()
  w.changed = { [MAIN]: ['a.ts'], [WORK]: ['b.ts'] }
  await start($, on, w)
  await $.tool.call({ tool: 'Bash', command: `cd ${WORK} && make` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

/** What each command names, with the session's folder clean. */
for (const [command, label] of [
  [`cd ${OTHER} && echo a > a.ts`, 'rounds'],
  [`git -C ${OTHER} commit -am a`, 'rounds'],
  [`git --no-pager -c user.name=me -C ${OTHER} commit -am a`, 'rounds'],
  [`cd ${OTHER}/src; make`, 'rounds'],
  ['cd ~/other && make', 'rounds'],
  ['cd "$HOME/other" && make', 'rounds'],
  ['cd ${HOME}/other\nmake', 'rounds'],
  ['cd ../app-work && make', 'feat/work'],
  ['cd .. && git -C app-work commit -am a', 'feat/work'],
  ["cd '../my repo' && make", 'spaced'],
  ['cd ../my\\ repo && make', 'spaced'],
  ['cd ../"my repo" && make', 'spaced'],
  // Several: the last one with changes.
  [`cd ${WORK} && make && cd ${OTHER} && make`, 'rounds'],
  [`cd ${OTHER} && make && cd /tmp && make`, 'rounds'],
] as const) {
  test(`no changes in the session's folder: the button follows the folder a command names (${command})`, async ($, on) => {
    const w = world()
    await start($, on, w, () => {
      w.changed = { [MAIN]: [], [WORK]: ['a.ts'], [OTHER]: ['a.ts'], [SPACED]: ['a.ts'] }
      return { result: {} }
    })
    expect(await shownLabel($)).toBe(undefined)
    await $.tool.call({ tool: 'Bash', command })
    expect(await shownLabel($)).toBe(`Open in ClueDiff: ${label} · 1 file`)
  })
}

for (const command of [
  'cd /tmp && make', // Outside git.
  `cd ${WORK} && make`, // No changes.
  'cd "$REPO" && git -C other commit -am a', // Not known: never guessed.
  'echo done',
]) {
  test(`no named folder with changes: no button (${command})`, async ($, on) => {
    const w = world()
    w.changed[OTHER] = ['a.ts']
    await start($, on, w)
    await $.tool.call({ tool: 'Bash', command })
    expect(await shownLabel($)).toBe(undefined)
  })
}

for (const line of ['local\tfilter.crypt.clean', 'worktree\tfilter.crypt.process', 'local\thook.x.command']) {
  test(`a named folder whose own git config has filters or hooks isn't followed (${line})`, async ($, on) => {
    const w = world()
    w.changed[OTHER] = ['a.ts']
    w.config[OTHER] = `${line}\n`
    await start($, on, w)
    await $.tool.call({ tool: 'Bash', command: `cd ${OTHER} && make` })
    expect(await shownLabel($)).toBe(undefined)
    expect(w.bases).not.toContain('fork') // Its files aren't compared.
  })
}

test("a named folder whose git config can't be read to its end isn't followed", async ($, on) => {
  const w = world()
  w.changed[OTHER] = ['a.ts']
  w.cut = 'config'
  await start($, on, w)
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER} && make` })
  expect(await shownLabel($)).toBe(undefined)
})

test("a command that moves the session to another repository: its worktrees aren't new, the button stays", async ($, on) => {
  const w = world()
  w.changed = { [MAIN]: [], [WORK]: ['a.ts'], [OTHER]: ['b.ts'] }
  await start($, on, w, () => {
    w.cwd = OTHER
    return { result: {} }
  })
  await $.tool.call({ tool: 'Write', file_path: `${WORK}/a.ts`, content: '' })
  w.cwd = MAIN
  await $.prompt.submit({ text: 'go on' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER}` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: feat/work · 1 file')
})

test("a command that moves the session away from a folder with changes: the button stays there", async ($, on) => {
  const w = world()
  w.changed = { [MAIN]: ['a.ts'], [WORK]: ['b.ts'] }
  await start($, on, w, () => {
    w.cwd = OTHER
    return { result: {} }
  })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER} && git -C ${WORK} commit -am b` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

test("five named folders without changes don't push out the session's folder", async ($, on) => {
  const w = world()
  w.changed[OTHER] = ['a.ts']
  await start($, on, w)
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER} && make` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: rounds · 1 file')
  w.changed = { [MAIN]: ['b.ts'], [OTHER]: [] }
  await $.tool.call({ tool: 'Bash', command: 'cd /tmp/1; cd /tmp/2; cd /tmp/3; cd /tmp/4; cd /tmp/5' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
})

test('only the last five folders are looked at, each once', async ($, on) => {
  const w = world()
  w.changed[OTHER] = ['a.ts']
  await start($, on, w)
  const four = ['/tmp/1', '/tmp/2', '/tmp/3', '/tmp/4'].map(folder => `cd ${folder}`).join('; ')
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER}; ${four}; cd /tmp/5` })
  expect(await shownLabel($)).toBe(undefined)
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER}; ${four}; ${four}` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: rounds · 1 file')
})

test('git runs without hooks and downloads', async ($, on) => {
  const w = world()
  w.changed[OTHER] = ['a.ts']
  await start($, on, w)
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER} && make` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: rounds · 1 file')
  for (const { argv, env } of w.ran) {
    expect(argv).toContain('core.hooksPath=/dev/null')
    expect(env).toEqual({ GIT_NO_LAZY_FETCH: '1' })
    if (argv.includes('diff')) expect(argv).toContain('--ignore-submodules=dirty')
    if (argv.includes('--show-toplevel')) expect(argv).toContain('safe.bareRepository=explicit')
  }
})

test("a read-only command that names a folder with changes doesn't show it", async ($, on) => {
  const w = world()
  w.changed[OTHER] = ['a.ts']
  await start($, on, w, () => ({ result: {}, isReadOnly: true }))
  await $.tool.call({ tool: 'Bash', command: `git -C ${OTHER} status` })
  expect(await shownLabel($)).toBe(undefined)
})

test('the named folder is followed though the turn ends at once, and a press opens it', async ($, on) => {
  const w = world()
  w.changed[OTHER] = ['a.ts']
  await start($, on, w)
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER} && make` })
  await $.prompt.submit({ text: 'go on' })
  const ui = await $.ui.mount(BAND)
  await settle(ui)
  expect((await ui.find({ key: 'open' }))?.text).toBe('Open in ClueDiff: rounds · 1 file')
  await ui.press({ key: 'open' })
  expect(w.opened).toEqual([OTHER])
  await ui.unmount()
})

test("the named folder has no changes left: a command in the session's folder shows that one again", async ($, on) => {
  const w = world()
  w.changed[OTHER] = ['a.ts']
  await start($, on, w)
  await $.tool.call({ tool: 'Bash', command: `cd ${OTHER} && make` })
  expect(await shownLabel($)).toBe('Open in ClueDiff: rounds · 1 file')
  w.changed = { [MAIN]: ['b.ts'], [OTHER]: [] }
  await $.tool.call({ tool: 'Bash', command: 'echo b > b.ts' })
  expect(await shownLabel($)).toBe('Open in ClueDiff: main · 1 file')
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

test("a check an edit overtakes doesn't show its worktree", async ($, on) => {
  const w = world()
  w.changed = { [MAIN]: ['a.ts'], [WORK]: ['b.ts'] }
  let releaseMain = () => {}
  let releaseWork = () => {}
  const main = new Promise<void>(resolve => (releaseMain = resolve))
  const work = new Promise<void>(resolve => (releaseWork = resolve))
  w.hold = e => (!e.argv.includes('diff') ? undefined : e.init?.cwd === MAIN ? main : work)
  await start($, on, w)
  const ui = await $.ui.mount(BAND)
  await settle(ui)
  await $.tool.call({ tool: 'Write', file_path: `${WORK}/b.ts`, content: '' })
  releaseMain()
  await settle(ui)
  expect(await ui.find({ key: 'open' })).toBe(undefined)
  releaseWork()
  await settle(ui)
  expect((await ui.find({ key: 'open' }))?.text).toBe('Open in ClueDiff: feat/work · 1 file')
  await ui.unmount()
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
