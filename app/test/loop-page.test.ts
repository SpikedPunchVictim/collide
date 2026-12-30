import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { type Loop, createLoop } from '../src/loop/index.ts'
import { flagParts, shownFlags, shownGuard } from '../src/loop/guard.ts'
import type { GuardSource, UserFlag } from '../src/loop/types.ts'
import { OwnerError } from '../src/owner/index.ts'
import type { TaskOutput } from '../src/owner/generated.ts'
import { TasksWorld, PLAN, task } from './support/tasks-world.ts'
import { WORLDS } from './support/worlds.ts'
import {
  World,
  board,
  claude,
  confirmationItem,
  diff,
  fileRun,
  hostItem,
  missingBoard,
  permissionItem,
  reviewItem,
  run,
  runRecord,
  sourceCheckItem,
  statusCheckItem,
  turn,
} from './support/loop-world.ts'

// The thin-loop page's state and its calls, over a scripted `FakeOwner` (ts-0081-wm; 0.15: a reducer for the page's
// state, so its tests need no browser). A test says what the daemon holds, pushes the event that tells the page, and
// reads the state the page would draw.

const open: Loop[] = []

async function pageOf(world: World): Promise<Loop> {
  const loop = createLoop(world.owner)
  open.push(loop)
  await loop.open()
  await loop.idle()
  return loop
}

afterEach(() => {
  for (const loop of open.splice(0)) loop.close()
})

/** A world with one board, where the page is ready for a prompt. */
function oneBoard(): World {
  const world = new World()
  world.boards = [board('b-1', '/work/repo')]
  return world
}

describe('a board whose folder moved', () => {
  function withMissing(): World {
    const world = new World()
    world.boards = [board('b-1', '/work/one'), missingBoard('b-2', '/work/old')]
    return world
  }

  test('is listed missing, and the page does not choose it for the person', async () => {
    const loop = await pageOf(withMissing())
    expect(loop.getState().boards.map((b) => b.missing === true)).toEqual([false, true])
    expect(loop.getState().boardId).toBe('b-1')
  })

  test('locating it keeps its id, points it at the new folder and makes it the board in use', async () => {
    const loop = await pageOf(withMissing())
    const outcome = await loop.locateBoard('b-2', '/work/new')
    expect(outcome).toEqual({ problem: null, note: null })
    const { boards, boardId } = loop.getState()
    expect(boards.map((b) => [b.id, b.root, b.missing === true])).toEqual([
      ['b-1', '/work/one', false],
      ['b-2', '/work/new', false],
    ])
    expect(boardId).toBe('b-2')
  })

  test('locating it passes on the note the daemon adds', async () => {
    const world = withMissing()
    world.locateNotes.set('/work/new', 'The check could not run.')
    const loop = await pageOf(world)
    expect(await loop.locateBoard('b-2', '/work/new')).toEqual({ problem: null, note: 'The check could not run.' })
  })

  test('a folder the daemon refuses gives its words, and the board stays missing', async () => {
    const world = withMissing()
    world.locateRefusals.set('/work/other', '`/work/other` is a different repository.')
    const loop = await pageOf(world)
    const outcome = await loop.locateBoard('b-2', '/work/other')
    expect(outcome).toEqual({ problem: '`/work/other` is a different repository.', note: null })
    expect(loop.getState().boards[1]).toMatchObject({ id: 'b-2', root: '/work/old', missing: true })
  })

  test('an empty folder is refused without asking the daemon', async () => {
    const world = withMissing()
    const loop = await pageOf(world)
    const before = world.owner.calls.length
    const outcome = await loop.locateBoard('b-2', '   ')
    expect(outcome.problem).not.toBeNull()
    expect(world.owner.calls.length).toBe(before)
  })

  test('refreshing the boards reads them again, so a folder that moved since shows as missing', async () => {
    const world = new World()
    world.boards = [board('b-1', '/work/one')]
    const loop = await pageOf(world)
    world.boards = [missingBoard('b-1', '/work/one')]
    await loop.refreshBoards()
    await loop.idle()
    expect(loop.getState().boards[0]?.missing).toBe(true)
  })
})

describe('the repository', () => {
  test('the boards come from board.list and the first is chosen', async () => {
    const world = new World()
    world.boards = [board('b-1', '/work/one'), board('b-2', '/work/two')]
    const loop = await pageOf(world)
    expect(loop.getState().boards.map((b) => b.id)).toEqual(['b-1', 'b-2'])
    expect(loop.getState().boardId).toBe('b-1')
  })

  test('a person can choose another board', async () => {
    const world = new World()
    world.boards = [board('b-1', '/work/one'), board('b-2', '/work/two')]
    const loop = await pageOf(world)
    loop.chooseBoard('b-2')
    expect(loop.getState().boardId).toBe('b-2')
  })

  test('a typed folder opens through board.open and is chosen', async () => {
    const world = oneBoard()
    world.folders.set('/work/new', board('b-9', '/work/new'))
    const loop = await pageOf(world)
    await loop.openFolder('/work/new')
    expect(world.callsTo('board.open')).toEqual([{ root: '/work/new' }])
    expect(loop.getState().boardId).toBe('b-9')
    expect(loop.getState().boards.map((b) => b.id)).toEqual(['b-1', 'b-9'])
  })

  test('a method handed to a component as a callback still works, as the page hands them', async () => {
    const world = oneBoard()
    world.folders.set('/work/new', board('b-9', '/work/new'))
    const loop = await pageOf(world)
    const { openFolder, chooseBoard } = loop
    await openFolder('/work/new')
    expect(loop.getState().boardId).toBe('b-9')
    chooseBoard('b-1')
    expect(loop.getState().boardId).toBe('b-1')
  })

  test('a folder that is not a checkout says what is wrong and chooses nothing', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.openFolder('/work/plain')
    expect(loop.getState().folderProblems).toEqual(['This folder is not a git repository.'])
    expect(loop.getState().boardId).toBe('b-1')
  })

  test('a blank folder makes no call', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.openFolder('   ')
    expect(world.callsTo('board.open')).toEqual([])
  })
})

describe('the two version chips', () => {
  test('the page reads daemon.agent_versions and keeps the Claude entry', async () => {
    const world = oneBoard()
    world.versions = { agents: [{ ...claude(), agent: 'other' }, claude()] }
    const loop = await pageOf(world)
    expect(loop.getState().versions?.in_use).toBe('2.1.325')
  })

  test('a daemon that cannot read the versions leaves the page working, with no chips', async () => {
    const world = oneBoard()
    world.versions = 'fails'
    const loop = await pageOf(world)
    expect(loop.getState().versions).toBeNull()
    expect(loop.getState().boardId).toBe('b-1')
  })
})

describe('the budget of a prompt', () => {
  test('starts as 2.50', async () => {
    const loop = await pageOf(oneBoard())
    expect(loop.getState().budget).toBe('2.50')
  })

  test('is what the person typed, sent as the number of dollars', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    loop.setBudget(' 1.25 ')
    await loop.startRun('Fix the typo')
    expect(world.callsTo('run.start')).toEqual([
      { board: 'b-1', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 1.25, presence: 'present' },
    ])
  })

  test.each(['', '  ', '0', '0.00', '-1', 'abc', '2,50'])('"%s" starts nothing and makes no task', async (typed) => {
    const world = oneBoard()
    const loop = await pageOf(world)
    loop.setBudget(typed)
    expect(await loop.startRun('Fix the typo')).toBe(false)
    expect(world.callsTo('task.apply')).toEqual([])
    expect(world.callsTo('run.start')).toEqual([])
  })

  test('a send-back carries the amount in the field', async () => {
    const { world, loop } = await inReview()
    loop.setBudget('0.75')
    await loop.reprompt('q-review', 'Also fix the title.')
    expect(world.callsTo('queue.answer')).toEqual([
      {
        item: 'q-review',
        answer: { type: 'reprompt', prompt: 'Also fix the title.', budget_usd: 0.75, presence: 'present' },
      },
    ])
  })

  test.each(['', '0', '-3', 'lots'])('a send-back with "%s" makes no call', async (typed) => {
    const { world, loop } = await inReview()
    loop.setBudget(typed)
    await loop.reprompt('q-review', 'Also fix the title.')
    expect(world.callsTo('queue.answer')).toEqual([])
  })
})

describe('the guard mode of a prompt (ts-0246-ft)', () => {
  test('is what the daemon says of the board, read when the page loads', async () => {
    const world = oneBoard()
    world.guards.set('b-1', { guard_mode: 'ask_everything', source: 'board', presence: 'present' })
    const loop = await pageOf(world)
    expect(world.callsTo('run.guard')).toEqual([{ board: 'b-1' }])
    expect(loop.getState().guard).toEqual({
      board: 'b-1',
      asked: null,
      facts: { guard_mode: 'ask_everything', source: 'board', presence: 'present' },
    })
    expect(loop.getState().guardChoice).toBeNull()
  })

  test('sends no mode with a launch when the person chose none', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix the typo')
    expect(world.callsTo('run.start')).toEqual([
      { board: 'b-1', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 2.5, presence: 'present' },
    ])
  })

  test('sends the mode the person chose with the launch', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    loop.setGuardMode('ask_everything')
    await loop.startRun('Fix the typo')
    expect(world.callsTo('run.start')).toEqual([
      {
        board: 'b-1',
        tasks: ['scratch:1'],
        workflow: 'collide/quick',
        budget_usd: 2.5,
        guard_mode: 'ask_everything',
        presence: 'present',
      },
    ])
  })

  test('is read again for a board that is chosen, and the answer of another board is dropped', async () => {
    const world = new World()
    world.boards = [board('b-1', '/work/one'), board('b-2', '/work/two')]
    world.guards.set('b-2', { guard_mode: 'ask_everything', source: 'default', presence: 'present' })
    const loop = await pageOf(world)
    loop.chooseBoard('b-2')
    await loop.idle()
    expect(world.callsTo('run.guard')).toEqual([{ board: 'b-1' }, { board: 'b-2' }])
    expect(loop.getState().guard?.board).toBe('b-2')
  })

  test('is left to the built-in default, and the page works, when the daemon cannot say', async () => {
    const world = oneBoard()
    world.guardFails = 'a value in your settings is not a guard mode'
    const loop = await pageOf(world)
    expect(loop.getState().guard).toBeNull()
    expect(loop.getState().problem).toBeNull()
    expect(await loop.startRun('Fix the typo')).toBe(true)
  })
})

describe('the flags of the person\'s own Claude settings (ts-0262-jp)', () => {
  const rule: UserFlag = { kind: 'allow_rule', name: 'Bash(git:*)', sentence: 'Your allow rule `Bash(git:*)` is Ask.' }
  const hook: UserFlag = { kind: 'hook', name: 'lint.sh', sentence: 'Your hook `lint.sh` is Ask.' }
  const calm: UserFlag = { kind: 'allow_rule', name: 'Bash(git:*)', sentence: 'Your allow rule `Bash(git:*)` is Calm.' }

  function flagged(): World {
    const world = oneBoard()
    world.guardFlags.set('b-1', { ask_everything: [rule, hook], contained: [calm] })
    return world
  }

  const shown = (loop: Loop) => {
    const { guardChoice, guard, boardId } = loop.getState()
    return shownFlags(guardChoice, guard, boardId)
  }

  test('are read with the board, in the mode the daemon says, and shown in the order it gave', async () => {
    const world = flagged()
    const loop = await pageOf(world)
    expect(world.callsTo('run.guard')).toEqual([{ board: 'b-1' }])
    expect(shown(loop)).toEqual([calm])
  })

  test('a mode switch asks run.guard with the new mode, and shows what it answers', async () => {
    const world = flagged()
    const loop = await pageOf(world)
    loop.setGuardMode('ask_everything')
    await loop.idle()
    expect(world.callsTo('run.guard')).toEqual([{ board: 'b-1' }, { board: 'b-1', guard_mode: 'ask_everything' }])
    expect(shown(loop)).toEqual([rule, hook])
  })

  test('between the switch and the answer, the lines of the old mode are not shown for the new one', async () => {
    const world = flagged()
    const loop = await pageOf(world)
    let release = () => {}
    world.guardGate = () => new Promise<void>((resolve) => (release = resolve))
    loop.setGuardMode('ask_everything')
    expect(shown(loop)).toEqual([])
    release()
    await loop.idle()
    expect(shown(loop)).toEqual([rule, hook])
  })

  test('a late answer for the mode that was switched away from is dropped', async () => {
    const world = flagged()
    const loop = await pageOf(world)
    let release = () => {}
    world.guardGate = (asked) =>
      asked === 'ask_everything' ? new Promise<void>((resolve) => (release = resolve)) : undefined
    loop.setGuardMode('ask_everything')
    loop.setGuardMode('contained')
    // The answer for contained comes first; the one for ask_everything comes after it and is not shown.
    await vi.waitFor(() => expect(shown(loop)).toEqual([calm]))
    release()
    await loop.idle()
    expect(shown(loop)).toEqual([calm])
    expect(loop.getState().guard?.asked).toBe('contained')
  })

  test('a board chosen after a mode was picked is read with that mode', async () => {
    const world = new World()
    world.boards = [board('b-1', '/work/one'), board('b-2', '/work/two')]
    world.guardFlags.set('b-2', { ask_everything: [hook] })
    const loop = await pageOf(world)
    loop.setGuardMode('ask_everything')
    loop.chooseBoard('b-2')
    await loop.idle()
    expect(world.callsTo('run.guard').at(-1)).toEqual({ board: 'b-2', guard_mode: 'ask_everything' })
    expect(shown(loop)).toEqual([hook])
  })

  test('are none for a board the daemon gave none for, and none after a read that failed', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    expect(shown(loop)).toEqual([])
    world.guardFails = 'no'
    loop.setGuardMode('ask_everything')
    await loop.idle()
    expect(shown(loop)).toEqual([])
  })
})

describe('a sentence of a flag, as the parts it is drawn from', () => {
  const flag = (name: string, sentence: string): UserFlag => ({ kind: 'hook', name, sentence })

  test('a backticked name is code, and the words around it are text', () => {
    expect(flagParts(flag('lint.sh', 'Your hook `lint.sh` runs first.'))).toEqual([
      { code: false, text: 'Your hook ' },
      { code: true, text: 'lint.sh' },
      { code: false, text: ' runs first.' },
    ])
  })

  test('a name with markup in it is kept as written', () => {
    expect(flagParts(flag('<b>x</b>*y*', 'Your hook `<b>x</b>*y*` runs first.'))).toEqual([
      { code: false, text: 'Your hook ' },
      { code: true, text: '<b>x</b>*y*' },
      { code: false, text: ' runs first.' },
    ])
  })

  test('a name with a backtick in it is still the one piece of code', () => {
    expect(flagParts(flag('Bash(echo `date`)', 'Your allow rule `Bash(echo `date`)` lets it run.'))).toEqual([
      { code: false, text: 'Your allow rule ' },
      { code: true, text: 'Bash(echo `date`)' },
      { code: false, text: ' lets it run.' },
    ])
  })

  test('a sentence without its name is split on its backticks', () => {
    expect(flagParts(flag('other', 'Your `hook` and `more'))).toEqual([
      { code: false, text: 'Your ' },
      { code: true, text: 'hook' },
      { code: false, text: ' and `more' },
    ])
  })

  test('a sentence with no backtick is one piece of text', () => {
    expect(flagParts(flag('x', 'Nothing here.'))).toEqual([{ code: false, text: 'Nothing here.' }])
  })
})

describe('the presence of a prompt (ts-0251-fc)', () => {
  test('starts present: nothing is refused for want of a person', async () => {
    const loop = await pageOf(oneBoard())
    expect(loop.getState().presence).toBe('present')
  })

  test('a launch carries present when the person chose nothing', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix the typo')
    expect(world.callsTo('run.start')).toEqual([
      { board: 'b-1', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 2.5, presence: 'present' },
    ])
  })

  test('a launch carries absent once the person chose Don\'t wait for me', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    loop.setPresence('absent')
    await loop.startRun('Fix the typo')
    expect(world.callsTo('run.start')).toEqual([
      { board: 'b-1', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 2.5, presence: 'absent' },
    ])
  })

  test('the choice can be taken back before the launch', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    loop.setPresence('absent')
    loop.setPresence('present')
    await loop.startRun('Fix the typo')
    expect(world.callsTo('run.start')[0]).toMatchObject({ presence: 'present' })
  })

  test('a send-back carries the choice, as it carries the amount', async () => {
    const { world, loop } = await inReview()
    loop.setPresence('absent')
    await loop.reprompt('q-review', 'Also fix the title.')
    expect(world.callsTo('queue.answer')).toEqual([
      {
        item: 'q-review',
        answer: { type: 'reprompt', prompt: 'Also fix the title.', budget_usd: 2.5, presence: 'absent' },
      },
    ])
  })

  test('a send-back with nothing chosen carries present', async () => {
    const { world, loop } = await inReview()
    await loop.reprompt('q-review', 'Also fix the title.')
    expect(world.callsTo('queue.answer')[0]).toMatchObject({ answer: { presence: 'present' } })
  })
})

describe('the guard mode shown', () => {
  const facts = (guard_mode: 'contained' | 'ask_everything', source: GuardSource, reason?: string) => ({
    board: 'b-1',
    asked: null,
    facts: { guard_mode, source, presence: 'present' as const, ...(reason === undefined ? {} : { reason }) },
  })

  test('before the daemon has said is contained, and no source is claimed', () => {
    expect(shownGuard(null, null, 'b-1')).toEqual({ mode: 'contained', source: null })
  })

  test.each([
    ['default', 'Your default'],
    ['board', 'This board'],
    ['launch', 'This launch'],
  ] as const)('the daemon\'s %s is said as "%s"', (source, words) => {
    expect(shownGuard(null, facts('ask_everything', source), 'b-1')).toEqual({ mode: 'ask_everything', source: words })
  })

  test('a choice of the person is "This launch", and beats what the daemon said of the board', () => {
    expect(shownGuard('contained', facts('ask_everything', 'board'), 'b-1')).toEqual({
      mode: 'contained',
      source: 'This launch',
    })
  })

  test('an untrusted author is the daemon\'s reason, and no choice overrides it', () => {
    const reason = 'The task\'s author is not trusted: every command and every edit asks first.'
    expect(shownGuard('contained', facts('ask_everything', 'untrusted_author', reason), 'b-1')).toEqual({
      mode: 'ask_everything',
      source: reason,
    })
  })

  test('what the daemon said of another board is not shown', () => {
    expect(shownGuard(null, facts('ask_everything', 'board'), 'b-2')).toEqual({ mode: 'contained', source: null })
  })
})

describe('the record of the run followed', () => {
  test('is read for the run on the card, and kept in the state', async () => {
    const world = oneBoard()
    world.records.set('r-1', runRecord('r-1', { budget_usd: 2.5, calls: [turn(0.84)] }))
    const loop = await pageOf(world)
    await loop.startRun('Fix the typo')
    await loop.idle()
    expect(world.callsTo('run.record')).toContainEqual({ run: 'r-1' })
    expect(loop.getState().record?.budget_usd).toBe(2.5)
  })

  test('is none when the daemon has none, and the page still works', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix the typo')
    await loop.idle()
    expect(loop.getState().record).toBeNull()
    expect(loop.getState().run?.id).toBe('r-1')
    expect(loop.getState().problem).toBeNull()
  })

  test('is the new run\'s after a send-back, not the one sent back', async () => {
    const { world, loop } = await inReview()
    world.records.set('r-1', runRecord('r-1', { calls: [turn(0.84)] }))
    world.records.set('r-2', runRecord('r-2', { calls: [turn(0.11)] }))
    world.onAnswer = () => {
      world.items = []
      world.addRun('b-1', run('r-2', 'scratch:1', { started_ms: 6_000 }))
    }
    await loop.reprompt('q-review', 'Also fix the title.')
    await loop.idle()
    expect(loop.getState().record?.run).toBe('r-2')
  })
})

describe('a prompt', () => {
  test('creates a scratch task and starts collide/quick on it, with the right board and key', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix the typo in the readme')
    expect(world.callsTo('task.apply')).toEqual([
      { board: 'b-1', source: 'scratch', apply: { op: 'create', args: { prompt: 'Fix the typo in the readme' } } },
    ])
    expect(world.callsTo('run.start')).toEqual([
      { board: 'b-1', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 2.5, presence: 'present' },
    ])
    const order = world.owner.calls.map((c) => c.method).filter((m) => m === 'task.apply' || m === 'run.start')
    expect(order).toEqual(['task.apply', 'run.start'])
  })

  test('is followed: the run, its task and its words are in the state', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix the typo in the readme')
    await loop.idle()
    expect(loop.getState().followed).toEqual({
      board: 'b-1',
      task: 'scratch:1',
      prompt: 'Fix the typo in the readme',
      run: 'r-1',
    })
    expect(loop.getState().run?.state).toEqual({ state: 'running' })
  })

  test('with only blanks makes no call', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('  \n ')
    expect(world.callsTo('task.apply')).toEqual([])
  })

  test('with no board makes no call and says to choose one', async () => {
    const world = new World()
    const loop = await pageOf(world)
    await loop.startRun('Fix it')
    expect(world.callsTo('task.apply')).toEqual([])
    expect(loop.getState().refusal).toBe('Choose a repository first.')
  })

  test('refused at the start shows its reason, and a second press makes no second task', async () => {
    const world = oneBoard()
    world.refuseStart = 'The checkout is on a detached HEAD.'
    const loop = await pageOf(world)
    await loop.startRun('Fix it')
    expect(loop.getState().refusal).toBe('The checkout is on a detached HEAD.')
    expect(loop.getState().followed).toBeNull()
    world.refuseStart = null
    await loop.startRun('Fix it')
    expect(world.callsTo('task.apply')).toHaveLength(1)
    expect(world.callsTo('run.start')).toHaveLength(2)
    expect(loop.getState().followed?.run).toBe('r-1')
    expect(loop.getState().refusal).toBeNull()
  })

  test('a different prompt after a refusal makes a new task', async () => {
    const world = oneBoard()
    world.refuseStart = 'No.'
    const loop = await pageOf(world)
    await loop.startRun('First')
    world.refuseStart = null
    await loop.startRun('Second')
    expect(world.callsTo('task.apply')).toHaveLength(2)
  })

  test('refused at the create shows its reason and starts no run', async () => {
    const world = oneBoard()
    world.refuseCreate = 'The prompt is too long.'
    const loop = await pageOf(world)
    await loop.startRun('Fix it')
    expect(loop.getState().refusal).toBe('The prompt is too long.')
    expect(world.callsTo('run.start')).toEqual([])
  })
})

describe('the run and its events', () => {
  test('a run event leads the page from working to the review item, with the diff', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix it')
    await loop.idle()
    expect(loop.getState().items).toEqual([])

    world.finish('r-1')
    world.announce('r-1')
    await loop.idle()

    const state = loop.getState()
    expect(state.run?.state).toEqual({ state: 'ended', outcome: 'done' })
    expect(state.items.map((i) => i.kind)).toEqual(['review'])
    expect(state.diff?.files.map((f) => f.path)).toEqual(['src/a.ts'])
    expect(world.callsTo('run.diff')).toEqual([{ run: 'r-1' }])
  })

  test('a queue.changed notice reloads the Queue', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix it')
    await loop.idle()
    world.items = [permissionItem('q-1', 'r-1', 'scratch:1')]
    world.owner.push({ method: 'queue.changed', params: { count: 1, added: ['q-1'], removed: [] } })
    await loop.idle()
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-1'])
  })

  test('an event that says nothing about runs or the Queue reloads nothing', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix it')
    await loop.idle()
    const before = world.owner.calls.length
    world.owner.push({
      method: 'daemon.event',
      params: {
        seq: 9,
        wall_ms: 1,
        actor: { kind: 'workflow' },
        experiment: null,
        body: { event: 'metric.reported', run: 'r-1', phase: 'agent', name: 'x', value: 1 } as never,
      },
    })
    await loop.idle()
    expect(world.owner.calls.length).toBe(before)
  })

  test('events that come together are met with one reload', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('Fix it')
    await loop.idle()
    const before = world.callsTo('run.get').length
    for (let i = 0; i < 5; i++) world.announce('r-1')
    await loop.idle()
    expect(world.callsTo('run.get').length - before).toBeLessThanOrEqual(2)
  })

  test('after close the page ignores the channel', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    loop.close()
    const before = world.owner.calls.length
    world.announce('r-1')
    await loop.idle()
    expect(world.owner.calls.length).toBe(before)
  })
})

/** The page with a run that has asked for a permission. */
async function asked(input?: unknown): Promise<{ world: World; loop: Loop }> {
  const world = oneBoard()
  const loop = await pageOf(world)
  await loop.startRun('Run the tests')
  await loop.idle()
  world.setRun('r-1', { state: { state: 'paused', cause: 'ask_human' } })
  world.items = [permissionItem('q-1', 'r-1', 'scratch:1', input)]
  world.announce('r-1')
  await loop.idle()
  return { world, loop }
}

describe('a permission request', () => {
  test('is in the Queue with what it asks', async () => {
    const { loop } = await asked({ command: 'cargo test' })
    const item = loop.getState().items[0]!
    expect(item.kind).toBe('permission')
    expect(item.permission?.input).toEqual({ command: 'cargo test' })
  })

  test('allow once answers with allow, and the item goes when the daemon takes the answer', async () => {
    const { world, loop } = await asked({ command: 'cargo test' })
    world.onAnswer = () => {
      world.items = []
      world.setRun('r-1', { state: { state: 'running' } })
    }
    await loop.allowOnce('q-1')
    expect(world.callsTo('queue.answer')).toEqual([
      { item: 'q-1', answer: { type: 'permission', reply: { type: 'allow' } } },
    ])
    expect(loop.getState().items).toEqual([])
    expect(loop.getState().run?.state).toEqual({ state: 'running' })
  })

  test('deny answers with deny', async () => {
    const { world, loop } = await asked()
    await loop.deny('q-1')
    expect(world.callsTo('queue.answer')).toEqual([
      { item: 'q-1', answer: { type: 'permission', reply: { type: 'deny' } } },
    ])
  })

  test('no code of the page can answer allow always', () => {
    // The answer type has no such reply (0.3), and the agent's own `allow_always` option is never read. Reading the
    // page's sources keeps a later edit from adding one.
    const folder = join(import.meta.dirname, '..', 'src', 'loop')
    for (const file of readdirSync(folder)) {
      const text = readFileSync(join(folder, file), 'utf8')
      expect(text, file).not.toMatch(/allow_always|always allow|allowAlways/i)
    }
  })

  test('an answer sent twice at once is sent once', async () => {
    const { world, loop } = await asked()
    await Promise.all([loop.allowOnce('q-1'), loop.allowOnce('q-1')])
    expect(world.callsTo('queue.answer')).toHaveLength(1)
  })
})

/** The page with a run that is working, and a record of it (which is where its held hosts are read). */
async function working(): Promise<{ world: World; loop: Loop }> {
  const world = oneBoard()
  const loop = await pageOf(world)
  await loop.startRun('Fetch the crate')
  await loop.idle()
  world.records.set('r-1', runRecord('r-1'))
  return { world, loop }
}

const HOST = 'registry.example.test'

/** The page with a run that asked for `HOST`. */
async function askedHost(git = false): Promise<{ world: World; loop: Loop }> {
  const { world, loop } = await working()
  world.hostAsk('r-1', git ? 'github.com' : HOST)
  await loop.idle()
  return { world, loop }
}

describe('a host the run wants (ts-0254-dc)', () => {
  test('is in the Queue with its host, role and phase, and holds the card on its run', async () => {
    const { loop } = await askedHost()
    const item = loop.getState().items[0]!
    expect(item.kind).toBe('network_host')
    expect(item.host).toEqual({ host: HOST, role: 'collide/builder', git: false })
    expect(item.phase).toBe('build')
  })

  test('allow for this run answers allow_run with the item, says what it covers, and lists the host', async () => {
    const { world, loop } = await askedHost()
    await loop.allowHostForRun('q-host-1')
    expect(world.callsTo('queue.answer')).toEqual([
      { item: 'q-host-1', answer: { type: 'host', reply: { type: 'allow_run' } } },
    ])
    const state = loop.getState()
    expect(state.items).toEqual([])
    expect(state.notice).toBe(
      `${HOST}: allowed for r-1, for the collide/builder role. It ends when the run ends; Revoke ends it sooner.`,
    )
    expect(state.record?.held_hosts?.map((h) => [h.host, h.role])).toEqual([[HOST, 'collide/builder']])
  })

  test('allow for this phase answers allow_phase and holds nothing', async () => {
    const { world, loop } = await askedHost(true)
    await loop.allowHostForPhase('q-host-1')
    expect(world.callsTo('queue.answer')).toEqual([
      { item: 'q-host-1', answer: { type: 'host', reply: { type: 'allow_phase' } } },
    ])
    expect(loop.getState().notice).toBe('github.com: allowed for this build phase. The next phase asks again.')
    expect(loop.getState().record?.held_hosts ?? []).toEqual([])
  })

  test('deny answers deny, with no message, and the run goes on', async () => {
    const { world, loop } = await askedHost()
    await loop.denyHost('q-host-1')
    expect(world.callsTo('queue.answer')).toEqual([
      { item: 'q-host-1', answer: { type: 'host', reply: { type: 'deny' } } },
    ])
    expect(loop.getState().notice).toBe('Denied. r-1 was told no, and goes on.')
    expect(loop.getState().record?.held_hosts ?? []).toEqual([])
  })

  test('a refusal of the daemon is the card\'s, in the daemon\'s words, and the item stays', async () => {
    const { loop } = await askedHost(true)
    await loop.allowHostForRun('q-host-1')
    expect(loop.getState().hostRefusal).toEqual({
      item: 'q-host-1',
      message: 'github.com serves git, so it can be allowed for this phase only. Allow it for this phase, or deny it.',
    })
    expect(loop.getState().refusal).toBeNull()
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-host-1'])
  })

  test('the card\'s refusal clears when the person answers again', async () => {
    const { loop } = await askedHost(true)
    await loop.allowHostForRun('q-host-1')
    await loop.allowHostForPhase('q-host-1')
    expect(loop.getState().hostRefusal).toBeNull()
  })

  test('the card\'s refusal clears when the card leaves', async () => {
    const { world, loop } = await askedHost(true)
    await loop.allowHostForRun('q-host-1')
    expect(loop.getState().hostRefusal).not.toBeNull()
    world.items = []
    world.announce('r-1')
    await loop.idle()
    expect(loop.getState().hostRefusal).toBeNull()
  })

  test('a failed call, which is not the daemon\'s refusal, still shows in the page\'s banner', async () => {
    const { world, loop } = await askedHost()
    world.onAnswer = () => {
      throw new Error('the shell lost the daemon')
    }
    await loop.denyHost('q-host-1')
    expect(loop.getState().hostRefusal).toBeNull()
    expect(loop.getState().refusal).toContain('the shell lost the daemon')
  })

  test('a second request for the host the run holds makes no card', async () => {
    const { world, loop } = await askedHost()
    await loop.allowHostForRun('q-host-1')
    world.hostAsk('r-1', HOST)
    await loop.idle()
    expect(loop.getState().items).toEqual([])
  })

  test('allow for this run settles another open card for the same host and role, and no other', async () => {
    const { world, loop } = await askedHost()
    world.hostAsk('r-1', HOST)
    world.hostAsk('r-1', 'cdn.example.test')
    await loop.idle()
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-host-1', 'q-host-2', 'q-host-3'])
    await loop.allowHostForRun('q-host-1')
    expect(loop.getState().items.map((i) => i.host?.host)).toEqual(['cdn.example.test'])
  })

  test('Revoke sends the run and the host, the row goes, and the notice says the phase running keeps it', async () => {
    const { world, loop } = await askedHost()
    await loop.allowHostForRun('q-host-1')
    await loop.revokeHost(HOST)
    expect(world.callsTo('run.revoke_host')).toEqual([{ run: 'r-1', host: HOST }])
    expect(loop.getState().record?.held_hosts ?? []).toEqual([])
    expect(loop.getState().notice).toBe(
      `Revoked. ${HOST} stays reachable until the current phase ends. The next phase asks again.`,
    )
    // The next request, from the next phase on, asks again.
    world.hostAsk('r-1', HOST)
    await loop.idle()
    expect(loop.getState().items.map((i) => i.kind)).toEqual(['network_host'])
  })

  test('a Revoke the daemon refuses shows its message, and the rows stay as the daemon has them', async () => {
    const { world, loop } = await askedHost()
    await loop.allowHostForRun('q-host-1')
    await loop.revokeHost('other.example.test')
    expect(loop.getState().hostRefusal).toEqual({
      item: null,
      message: 'Run r-1 holds no allow for other.example.test.',
    })
    expect(loop.getState().refusal).toBeNull()
    expect(loop.getState().record?.held_hosts?.map((h) => h.host)).toEqual([HOST])
    expect(world.callsTo('run.revoke_host')).toHaveLength(1)
  })

  test('a Revoke with no run on the page sends nothing', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.revokeHost(HOST)
    expect(world.callsTo('run.revoke_host')).toEqual([])
  })

  test('the hosts come from the daemon: one held by another window shows after its decision event', async () => {
    const { world, loop } = await working()
    world.heldHosts.set('r-1', [{ host: HOST, role: 'collide/builder', since_ms: 4_000_000 }])
    expect(loop.getState().record?.held_hosts).toBeUndefined()
    world.owner.push({
      method: 'daemon.event',
      params: {
        seq: 9,
        wall_ms: 1,
        actor: { kind: 'person' },
        experiment: null,
        body: { event: 'guard.decision', run: 'r-1', phase: 'build' } as never,
      },
    })
    await loop.idle()
    expect(loop.getState().record?.held_hosts?.map((h) => h.host)).toEqual([HOST])
  })

  test('after the run ends the daemon gives no hosts', async () => {
    const { world, loop } = await askedHost()
    await loop.allowHostForRun('q-host-1')
    world.finish('r-1')
    world.announce('r-1')
    await loop.idle()
    expect(loop.getState().record?.held_hosts ?? []).toEqual([])
  })

  test('its item of the opened run holds the card the same way, and lets go when answered', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Old words', run('r-a', 'scratch:1', { started_ms: 500 }))
    world.items = [hostItem('q-a', 'r-a', 'scratch:1', HOST)]
    const loop = await pageOf(world)
    await loop.openItem('q-a')
    world.addRun('b-1', fileRun('r-file', { started_ms: 900 }))
    world.announce('r-file')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-a')
    world.items = []
    world.announce('r-a')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-file')
  })
})

describe('a confirmation the CLI asked for', () => {
  test('is in the Queue with no run, accepting it answers accept, and dismissing it answers dismiss', async () => {
    const world = oneBoard()
    world.items = [confirmationItem('confirm-1', 'plan:pr-0003-km')]
    const loop = await pageOf(world)
    expect(loop.getState().items.map((item) => item.kind)).toEqual(['confirmation'])

    await loop.accept('confirm-1')
    await loop.dismiss('confirm-1')

    expect(world.callsTo('queue.answer')).toEqual([
      { item: 'confirm-1', answer: { type: 'accept' } },
      { item: 'confirm-1', answer: { type: 'dismiss' } },
    ])
  })

  test('says it was dismissed, and that accepting it wrote it', async () => {
    const world = oneBoard()
    world.items = [confirmationItem('confirm-1', 'plan:pr-0003-km')]
    const loop = await pageOf(world)

    await loop.dismiss('confirm-1')
    expect(loop.getState().notice).toBe('Dismissed. Nothing was written.')

    await loop.accept('confirm-1')
    expect(loop.getState().notice).toBe('Accepted.')
  })
})

describe('a source that could not be checked (ts-0289-fe)', () => {
  const ITEM = 'source-check:b-1:github'
  function stale(): World {
    const world = oneBoard()
    world.listedSources = [{ ...PLAN, name: 'github', pack: 'collide/github' }, PLAN]
    world.listedKeys = ['github:acme/shop#1', 'github:acme/shop#2', 'github:acme/shop#3', 'plan:ts-0001-aa']
    world.items = [sourceCheckItem('b-1', 'github')]
    return world
  }

  test('is in the Queue with no run, and the page reads its pack and how many of its tasks are here', async () => {
    const loop = await pageOf(stale())
    expect(loop.getState().items.map((item) => [item.kind, item.run ?? null])).toEqual([['source_check', null]])
    expect(loop.getState().sourceFacts[ITEM]).toEqual({ pack: 'collide/github', kept: 3 })
  })

  test('a board that cannot list its tasks leaves the card with no facts, and the page working', async () => {
    const world = stale()
    world.refuseList = 'the listing is not ready'
    const loop = await pageOf(world)
    expect(loop.getState().items).toHaveLength(1)
    expect(loop.getState().sourceFacts[ITEM]).toEqual({ pack: null, kept: null })
    expect(loop.getState().problem).toBeNull()
  })

  test('no listing is read for a Queue with no such card', async () => {
    const world = oneBoard()
    world.items = [confirmationItem('confirm-1', 'plan:pr-0003-km')]
    await pageOf(world)
    expect(world.callsTo('task.list')).toEqual([])
  })

  test('Retry answers retry, and a good check says so and the card is gone', async () => {
    const world = stale()
    world.onAnswer = () => {
      world.items = []
    }
    const loop = await pageOf(world)
    await loop.retry(ITEM)
    expect(world.callsTo('queue.answer')).toEqual([{ item: ITEM, answer: { type: 'retry' } }])
    expect(loop.getState().notice).toBe('github checked: it is fresh. The card is gone.')
    expect(loop.getState().items).toEqual([])
  })

  test('Retry on a source still stale says so, and the card stays', async () => {
    const world = stale()
    world.answerResult = () => ({ item: ITEM, outcome: 'queued' })
    const loop = await pageOf(world)
    await loop.retry(ITEM)
    expect(loop.getState().notice).toBe('github still could not be checked. The card stays, and so do its tasks.')
    expect(loop.getState().items).toHaveLength(1)
  })

  test('Dismiss answers dismiss, and says when it comes back', async () => {
    const world = stale()
    const loop = await pageOf(world)
    await loop.dismiss(ITEM)
    expect(world.callsTo('queue.answer')).toEqual([{ item: ITEM, answer: { type: 'dismiss' } }])
    expect(loop.getState().notice).toBe(
      'Dismissed. It shows again if github is fresh and fails again, or after a restart.',
    )
  })
})

describe('a status the board does not map (ts-0300-rw)', () => {
  const ITEM = 'status-check:b-1:github:Review'
  function unmapped(): World {
    const world = oneBoard()
    world.listedSources = [{ ...PLAN, name: 'github', pack: 'collide/github' }, PLAN]
    world.listedKeys = ['github:acme/shop#1', 'github:acme/shop#2', 'github:acme/shop#3', 'plan:ts-0001-aa']
    world.listedStatus.set('github:acme/shop#1', 'Review')
    world.listedStatus.set('github:acme/shop#2', 'Review')
    world.listedStatus.set('github:acme/shop#3', 'Todo')
    world.items = [statusCheckItem('b-1', 'github', 'Review')]
    return world
  }

  test('is in the Queue with no run, and the page reads its pack and how many tasks have the status', async () => {
    const loop = await pageOf(unmapped())
    expect(loop.getState().items.map((item) => [item.kind, item.run ?? null])).toEqual([['status_check', null]])
    expect(loop.getState().sourceFacts[ITEM]).toEqual({ pack: 'collide/github', kept: 2 })
  })

  test('a status with a colon in it is found in the id, and counted', async () => {
    const world = unmapped()
    world.listedStatus.set('github:acme/shop#3', 'QA: second pass')
    world.items = [statusCheckItem('b-1', 'github', 'QA: second pass')]
    const loop = await pageOf(world)
    expect(loop.getState().sourceFacts['status-check:b-1:github:QA: second pass']).toEqual({
      pack: 'collide/github',
      kept: 1,
    })
  })

  test('a board that cannot list its tasks leaves the card with no facts, and the page working', async () => {
    const world = unmapped()
    world.refuseList = 'the listing is not ready'
    const loop = await pageOf(world)
    expect(loop.getState().items).toHaveLength(1)
    expect(loop.getState().sourceFacts[ITEM]).toEqual({ pack: null, kept: null })
    expect(loop.getState().problem).toBeNull()
  })

  test('Dismiss answers dismiss, and says the card comes back after a restart, the column staying marked', async () => {
    const world = unmapped()
    world.onAnswer = () => {
      world.items = []
    }
    const loop = await pageOf(world)
    await loop.dismiss(ITEM)
    expect(world.callsTo('queue.answer')).toEqual([{ item: ITEM, answer: { type: 'dismiss' } }])
    expect(loop.getState().notice).toBe('Dismissed. It shows again after a restart, while the option stays unmapped.')
    expect(loop.getState().items).toEqual([])
  })
})

/** The page with a run that finished and waits for review. */
async function inReview(): Promise<{ world: World; loop: Loop }> {
  const world = oneBoard()
  const loop = await pageOf(world)
  await loop.startRun('Fix the typo')
  await loop.idle()
  world.finish('r-1')
  world.announce('r-1')
  await loop.idle()
  return { world, loop }
}

describe('the review item', () => {
  test('picking a file loads its patch, and picking nothing clears it', async () => {
    const { world, loop } = await inReview()
    await loop.pickFile('src/a.ts')
    expect(world.callsTo('run.diff')).toContainEqual({ run: 'r-1', path: 'src/a.ts' })
    expect(loop.getState().picked).toBe('src/a.ts')
    expect(loop.getState().patch?.text).toContain('+new')
    await loop.pickFile(null)
    expect(loop.getState().picked).toBeNull()
    expect(loop.getState().patch).toBeNull()
  })

  test('accept sends accept, and a merged answer is told in words', async () => {
    const { world, loop } = await inReview()
    world.answerResult = () => ({ outcome: 'merged', commit: 'c0ffee' })
    world.onAnswer = () => {
      world.items = []
      world.setRun('r-1', { state: { state: 'ended', outcome: 'accepted' } })
    }
    await loop.accept('q-review')
    expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-review', answer: { type: 'accept' } }])
    expect(loop.getState().items).toEqual([])
    expect(loop.getState().notice).toBe('Accepted. The work is merged into your checkout.')
    expect(loop.getState().refusal).toBeNull()
  })

  test('a refused accept shows the reason and the item stays', async () => {
    const { world, loop } = await inReview()
    world.answerResult = () => ({
      outcome: 'refused',
      message: 'Your checkout is on `dev`, not `main`. Switch to `main`, then accept again.',
    })
    await loop.accept('q-review')
    expect(loop.getState().refusal).toBe(
      'Your checkout is on `dev`, not `main`. Switch to `main`, then accept again.',
    )
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-review'])
    expect(loop.getState().notice).toBeNull()
  })

  test('a refusal goes when the person tries something else that works', async () => {
    const { world, loop } = await inReview()
    world.answerResult = () => ({ outcome: 'refused', message: 'No.' })
    await loop.accept('q-review')
    world.answerResult = () => ({ outcome: 'done' })
    await loop.accept('q-review')
    expect(loop.getState().refusal).toBeNull()
  })

  test('an accept that was queued says it needs another step', async () => {
    const { world, loop } = await inReview()
    world.answerResult = () => ({ outcome: 'queued', item: 'q-2' })
    await loop.accept('q-review')
    expect(loop.getState().notice).toBe('Collide could not finish this and added another item that needs you.')
  })

  test('an answer that fails shows the failure and the item stays', async () => {
    const { world, loop } = await inReview()
    world.owner.handle('queue.answer', () => {
      throw new OwnerError(-32000, 'the connection dropped; the answer may have taken effect')
    })
    await loop.accept('q-review')
    expect(loop.getState().refusal).toBe('the connection dropped; the answer may have taken effect')
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-review'])
  })

  test('send back sends the words as given and follows the new run', async () => {
    const { world, loop } = await inReview()
    world.onAnswer = () => {
      world.items = []
      world.addRun('b-1', run('r-2', 'scratch:1', { started_ms: 6_000 }))
    }
    await loop.reprompt('q-review', '  Also fix the title.\n')
    expect(world.callsTo('queue.answer')).toEqual([
      {
        item: 'q-review',
        answer: { type: 'reprompt', prompt: '  Also fix the title.\n', budget_usd: 2.5, presence: 'present' },
      },
    ])
    expect(loop.getState().followed?.run).toBe('r-2')
    expect(loop.getState().run?.id).toBe('r-2')
    expect(loop.getState().diff).toBeNull()
    expect(loop.getState().picked).toBeNull()
  })

  test('send back with blank words makes no call', async () => {
    const { world, loop } = await inReview()
    await loop.reprompt('q-review', '  \n')
    expect(world.callsTo('queue.answer')).toEqual([])
  })

  test('discard needs a second press, and the first press sends nothing', async () => {
    const { world, loop } = await inReview()
    await loop.discard('q-review')
    expect(world.callsTo('queue.answer')).toEqual([])
    expect(loop.getState().confirmingDiscard).toBe(true)
    await loop.discard('q-review')
    expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-review', answer: { type: 'discard' } }])
    expect(loop.getState().confirmingDiscard).toBe(false)
  })

  test('keeping the work after the first press sends nothing and the next press asks again', async () => {
    const { world, loop } = await inReview()
    await loop.discard('q-review')
    loop.keep()
    expect(loop.getState().confirmingDiscard).toBe(false)
    await loop.discard('q-review')
    expect(world.callsTo('queue.answer')).toEqual([])
    expect(loop.getState().confirmingDiscard).toBe(true)
  })

  test('another answer ends a question about discarding', async () => {
    const { loop } = await inReview()
    await loop.discard('q-review')
    await loop.reprompt('q-review', 'More')
    expect(loop.getState().confirmingDiscard).toBe(false)
  })
})

describe('discard (ts-0160-th)', () => {
  const refusal = 'Git could not read the branch `collide/r-1`: could not run `git`: No such file or directory'

  /** r-1 has its review item and r-2, a newer run, has one too: the owner's two stale items. */
  async function twoReviews(): Promise<{ world: World; loop: Loop }> {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'First prompt', run('r-1', 'scratch:1', { started_ms: 1_000 }))
    world.addRun('b-1', run('r-2', 'scratch:1', { started_ms: 2_000 }))
    world.setRun('r-1', { state: { state: 'ended', outcome: 'done' } })
    world.setRun('r-2', { state: { state: 'ended', outcome: 'done' } })
    world.items = [reviewItem('q-1', 'r-1', 'scratch:1'), reviewItem('q-2', 'r-2', 'scratch:1')]
    world.diffs.set('r-1', diff())
    world.diffs.set('r-2', diff())
    const loop = await pageOf(world)
    return { world, loop }
  }

  test('answers the item of the run on the card, not the first item of the Queue', async () => {
    const { world, loop } = await twoReviews()
    expect(loop.getState().run?.id).toBe('r-2')
    await loop.discard('q-2')
    await loop.discard('q-2')
    expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-2', answer: { type: 'discard' } }])
  })

  test('a question about discarding does not carry over to the item that is opened next', async () => {
    const { world, loop } = await twoReviews()
    await loop.discard('q-2')
    expect(loop.getState().confirmingDiscard).toBe(true)
    await loop.openItem('q-1')
    expect(loop.getState().run?.id).toBe('r-1')
    expect(loop.getState().confirmingDiscard).toBe(false)
    await loop.discard('q-1')
    expect(world.callsTo('queue.answer')).toEqual([])
  })

  test('a refused discard keeps its words through the reload that follows it', async () => {
    const { world, loop } = await twoReviews()
    world.answerResult = () => ({ outcome: 'refused', message: refusal })
    await loop.discard('q-2')
    await loop.discard('q-2')
    await loop.idle()
    expect(world.callsTo('queue.list').length).toBeGreaterThan(1)
    expect(loop.getState().refusal).toBe(refusal)
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-1', 'q-2'])
  })

  test('opening a run says so until its cards are read', async () => {
    const { loop } = await twoReviews()
    const seen: (string | null)[] = []
    loop.subscribe(() => seen.push(loop.getState().opening))
    const opened = loop.openItem('q-1')
    expect(loop.getState().opening).toBe('q-1')
    await opened
    expect(seen.at(-1)).toBeNull()
    expect(loop.getState().items.length).toBeGreaterThan(0)
  })

  test('a run that cannot be opened says why at its card, and trying again drops the words', async () => {
    const { world, loop } = await twoReviews()
    const real = world.owner.rpc.bind(world.owner)
    world.owner.rpc = (async (method: string, ...rest: unknown[]) => {
      if (method === 'run.get') throw new Error('the daemon did not answer')
      return (real as (...all: unknown[]) => unknown)(method, ...rest)
    }) as never
    await loop.openItem('q-1')
    expect(loop.getState()).toMatchObject({ opening: null, refusalItem: 'q-1' })
    expect(loop.getState().refusal).toContain('the daemon did not answer')
    world.owner.rpc = real
    await loop.openItem('q-1')
    expect(loop.getState()).toMatchObject({ opening: null, refusalItem: null, refusal: null })
    expect(loop.getState().run?.id).toBe('r-1')
  })

  test('an answer to a request of a run that is not followed is sent, and says what it did', async () => {
    const { world, loop } = await twoReviews()
    world.items = [...world.items, permissionItem('q-p', 'r-1', 'scratch:1')]
    world.announce('r-1')
    await loop.idle()
    const sent = loop.allowOnce('q-p')
    expect(loop.getState().answering).toBe('q-p')
    await sent
    expect(world.callsTo('queue.answer')).toMatchObject([{ item: 'q-p', answer: { type: 'permission' } }])
    expect(loop.getState()).toMatchObject({ answering: null })
    expect(loop.getState().notice).toBe('Allowed once. The agent carries on.')
  })

  test('a refused answer to a request names its card', async () => {
    const { world, loop } = await twoReviews()
    world.items = [...world.items, permissionItem('q-p', 'r-1', 'scratch:1')]
    world.announce('r-1')
    await loop.idle()
    world.answerResult = () => ({ outcome: 'refused', message: 'The agent is gone.' })
    await loop.deny('q-p')
    expect(loop.getState()).toMatchObject({ refusal: 'The agent is gone.', refusalItem: 'q-p', answering: null })
  })

  test('a refused discard keeps its words when the card moves to another run', async () => {
    const { world, loop } = await twoReviews()
    world.answerResult = () => ({ outcome: 'refused', message: refusal })
    await loop.discard('q-2')
    await loop.discard('q-2')
    await loop.openItem('q-1')
    expect(loop.getState().run?.id).toBe('r-1')
    expect(loop.getState().refusal).toBe(refusal)
  })

  test('a refused discard keeps its words when a newer run takes the card', async () => {
    const { world, loop } = await twoReviews()
    world.answerResult = () => ({ outcome: 'refused', message: refusal })
    await loop.discard('q-2')
    await loop.discard('q-2')
    // The refused item is answered by someone else, so nothing holds the card on r-2 any more.
    world.items = [reviewItem('q-1', 'r-1', 'scratch:1')]
    world.addRun('b-1', run('r-3', 'scratch:1', { started_ms: 3_000 }))
    world.announce('r-3')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-3')
    expect(loop.getState().refusal).toBe(refusal)
  })

  test('the person dismisses the words of a refusal, and they stay until then', async () => {
    const { world, loop } = await twoReviews()
    world.answerResult = () => ({ outcome: 'refused', message: refusal })
    await loop.discard('q-2')
    await loop.discard('q-2')
    world.announce('r-2')
    await loop.idle()
    expect(loop.getState().refusal).toBe(refusal)
    loop.dismissRefusal()
    expect(loop.getState().refusal).toBeNull()
  })

  test('a review whose changes cannot be read still shows, and can be discarded', async () => {
    const { world, loop } = await twoReviews()
    world.diffs.delete('r-2')
    world.announce('r-2')
    await loop.idle()
    expect(loop.getState().problem).toBeNull()
    expect(loop.getState().run?.id).toBe('r-2')
    expect(loop.getState().diff).toBeNull()
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-1', 'q-2'])
    await loop.discard('q-2')
    await loop.discard('q-2')
    expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-2', answer: { type: 'discard' } }])
  })

  test('a discard that went through with a note says the note', async () => {
    const { world, loop } = await twoReviews()
    const note = 'The repository /work/repo is gone, so the branch collide/r-2 went with it.'
    world.answerResult = () => ({ outcome: 'discarded', note })
    world.onAnswer = () => {
      world.items = world.items.filter((i) => i.id !== 'q-2')
    }
    await loop.discard('q-2')
    await loop.discard('q-2')
    expect(loop.getState().notice).toBe(`Discarded. The work and its copy of the project are deleted. ${note}`)
    expect(loop.getState().refusal).toBeNull()
  })
})

describe('the notice after a re-prompt', () => {
  const sentBack = 'Sent back. The agent is working on it again.'

  /** A re-prompt on the review item of r-1; the daemon starts r-2 on the same task. */
  async function reprompted(): Promise<{ world: World; loop: Loop }> {
    const { world, loop } = await inReview()
    world.onAnswer = () => {
      world.items = []
      world.addRun('b-1', run('r-2', 'scratch:1', { started_ms: 6_000 }))
    }
    await loop.reprompt('q-review', 'Also fix the title.')
    return { world, loop }
  }

  test('the runs are read again when asked, for what no event tells', async () => {
    const { world, loop } = await inReview()
    world.setRun('r-1', { last_output_ms: 7_000 })
    await loop.refreshRuns()
    expect(loop.getState().runs.find((each) => each.id === 'r-1')?.last_output_ms).toBe(7_000)
  })

  test('a run chosen on the Overview keeps its place when another starts, until the page is left', async () => {
    const { world, loop } = await inReview()
    world.addRun('b-1', run('r-0', 'scratch:1', { started_ms: 1 }))
    await loop.selectRun('r-0')
    loop.holdChosen(true)
    world.addRun('b-1', run('r-9', 'scratch:1', { started_ms: 9_000 }))
    world.announce('r-9')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-0')
    loop.holdChosen(false)
    world.announce('r-9')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-9')
  })

  test('a run the page holds gives its place to the run that goes on with the work sent back', async () => {
    const { world, loop } = await inReview()
    const held = loop.getState().run!.id
    await loop.selectRun(held)
    loop.holdChosen(true)
    await loop.reprompt('q-review', 'Also fix the title.')
    world.addRun('b-1', run('r-9', 'scratch:1', { started_ms: 9_000 }))
    world.announce('r-9')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-9')
  })

  test('a re-prompt followed by the first events of the new run keeps the notice', async () => {
    const { world, loop } = await reprompted()
    world.announce('r-2')
    await loop.idle()
    expect(loop.getState().followed?.run).toBe('r-2')
    expect(loop.getState().notice).toBe(sentBack)
  })

  test('the review item of the new run clears the notice', async () => {
    const { world, loop } = await reprompted()
    world.finish('r-2', 'q-2')
    world.announce('r-2')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-2')
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-2'])
    expect(loop.getState().notice).toBeNull()
  })

  test('the old run, still ended and listed before the new one starts, does not clear the notice', async () => {
    const { world, loop } = await inReview()
    world.onAnswer = () => {
      world.items = []
    }
    await loop.reprompt('q-review', 'Also fix the title.')
    world.announce('r-1')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-1')
    expect(loop.getState().notice).toBe(sentBack)
  })

  test('a new prompt clears the notice', async () => {
    const { loop } = await reprompted()
    await loop.startRun('Something else')
    await loop.idle()
    expect(loop.getState().notice).toBeNull()
  })
})

describe('closing the window and opening it again', () => {
  test('a run that is live shows the same run, with its words', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:7', 'Rename the module', run('r-7', 'scratch:7'))
    const loop = await pageOf(world)
    const state = loop.getState()
    expect(state.followed).toEqual({ board: 'b-1', task: 'scratch:7', prompt: 'Rename the module', run: 'r-7' })
    expect(state.run?.id).toBe('r-7')
    expect(state.run?.state).toEqual({ state: 'running' })
    expect(state.boardId).toBe('b-1')
    expect(world.callsTo('run.list').length).toBeGreaterThan(0)
    expect(world.callsTo('queue.list').length).toBeGreaterThan(0)
  })

  test('a review item that waits shows the same item, its run and its diff', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:7', 'Rename the module', run('r-7', 'scratch:7'))
    world.finish('r-7')
    const loop = await pageOf(world)
    const state = loop.getState()
    expect(state.items.map((i) => i.id)).toEqual(['q-review'])
    expect(state.followed?.run).toBe('r-7')
    expect(state.run?.state).toEqual({ state: 'ended', outcome: 'done' })
    expect(state.diff?.files).toHaveLength(1)
  })

  test('the run is found on the board that holds it when there are two', async () => {
    const world = new World()
    world.boards = [board('b-1', '/work/one'), board('b-2', '/work/two')]
    world.seed('b-2', 'scratch:1', 'On the second board', run('r-1', 'scratch:1'))
    const loop = await pageOf(world)
    expect(loop.getState().followed).toEqual({
      board: 'b-2',
      task: 'scratch:1',
      prompt: 'On the second board',
      run: 'r-1',
    })
    expect(loop.getState().boardId).toBe('b-2')
  })

  test('a newer run is followed before an older run that has a waiting item (ts-0159-ra)', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Old', run('r-1', 'scratch:1', { started_ms: 1_000 }))
    world.seed('b-1', 'scratch:2', 'New', run('r-2', 'scratch:2', { started_ms: 9_000 }))
    world.items = [permissionItem('q-1', 'r-1', 'scratch:1')]
    const loop = await pageOf(world)
    expect(loop.getState().followed?.run).toBe('r-2')
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-1'])
  })

  test('with no run and no item the page shows an empty loop', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    expect(loop.getState().followed).toBeNull()
    expect(loop.getState().run).toBeNull()
    expect(loop.getState().loading).toBe(false)
  })

  test('another item of the Queue can be opened, and the page then follows its run', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'First', run('r-1', 'scratch:1'))
    world.seed('b-1', 'scratch:2', 'Second', run('r-2', 'scratch:2', { started_ms: 3_000 }))
    world.items = [permissionItem('q-1', 'r-1', 'scratch:1'), reviewItem('q-2', 'r-2', 'scratch:2')]
    world.diffs.set('r-2', diff())
    const loop = await pageOf(world)
    expect(loop.getState().followed?.run).toBe('r-2')
    await loop.openItem('q-1')
    expect(loop.getState().followed).toMatchObject({ run: 'r-1', prompt: 'First' })
  })

  test('a load that fails says so in words and the page can load again', async () => {
    const world = oneBoard()
    world.owner.handle('board.list', () => {
      throw new OwnerError(-32603, 'the daemon is not running')
    })
    const loop = await pageOf(world)
    expect(loop.getState().problem).toBe('Could not reach Collide: the daemon is not running')
    expect(loop.getState().loading).toBe(false)
  })
})

describe('the newest run (ts-0159-ra)', () => {
  /** The page open on run A of a task. Its Review item waits when `waiting` is true, else it still runs. */
  async function following(world: World, waiting: boolean): Promise<Loop> {
    world.seed('b-1', 'scratch:1', 'Old words', run('r-a', 'scratch:1', { started_ms: 500 }))
    if (waiting) world.finish('r-a', 'q-a')
    const loop = await pageOf(world)
    expect(loop.getState().followed?.run).toBe('r-a')
    return loop
  }

  /** What the daemon sends when `collide run` starts a file run. */
  function startFileRun(world: World, id: string, startedMs = 8_000): void {
    world.addRun('b-1', fileRun(id, { started_ms: startedMs }))
    world.announce(id)
  }

  /** The person answered A's item: the Queue no longer holds it. */
  function answered(world: World): void {
    world.items = []
    world.owner.push({ method: 'queue.changed', params: { count: 0, added: [], removed: ['q-a'] } })
  }

  test('a file run that starts while the followed run runs shows on the card', async () => {
    const world = oneBoard()
    const loop = await following(world, false)
    startFileRun(world, 'r-file')
    await loop.idle()
    expect(loop.getState().followed).toEqual({ board: null, task: null, prompt: null, run: 'r-file' })
  })

  test('a run that is there when the page opens wins over the Review item of an older run', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Old words', run('r-a', 'scratch:1', { started_ms: 500 }))
    world.finish('r-a', 'q-a')
    world.addRun('b-1', fileRun('r-file', { started_ms: 8_000 }))
    const loop = await pageOf(world)
    expect(loop.getState().followed?.run).toBe('r-file')
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-a'])
  })

  test('a run of another task that starts while the followed run runs shows on the card', async () => {
    const world = oneBoard()
    const loop = await following(world, false)
    world.seed('b-1', 'scratch:2', 'Other words', run('r-b', 'scratch:2', { started_ms: 8_000 }))
    world.announce('r-b')
    await loop.idle()
    expect(loop.getState().followed).toEqual({ board: 'b-1', task: 'scratch:2', prompt: 'Other words', run: 'r-b' })
  })

  test('a run started from the page shows, and the older run stays in the Queue', async () => {
    const world = oneBoard()
    const loop = await following(world, true)
    await loop.startRun('New prompt')
    await loop.idle()
    expect(loop.getState().followed).toMatchObject({ task: 'scratch:1', prompt: 'New prompt' })
    expect(loop.getState().run?.id).toBe('r-1')
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-a'])
  })

  test('a run the page followed by itself, with its Review item waiting, does not hold the card', async () => {
    const world = oneBoard()
    const loop = await following(world, true)
    startFileRun(world, 'r-file')
    await loop.idle()
    expect(loop.getState().followed).toEqual({ board: null, task: null, prompt: null, run: 'r-file' })
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-a'])
  })

  test('a file run that starts while the opened run has a Review item waiting does not take the card', async () => {
    const world = oneBoard()
    const loop = await following(world, true)
    await loop.openItem('q-a')
    startFileRun(world, 'r-file')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-a')
    expect(loop.getState().diff?.files).toHaveLength(1)
    expect(loop.getState().items.map((i) => i.id)).toEqual(['q-a'])
  })

  test('the held run takes the card at the next sync after the Review item is answered', async () => {
    const world = oneBoard()
    const loop = await following(world, true)
    await loop.openItem('q-a')
    startFileRun(world, 'r-file')
    await loop.idle()
    world.announce('r-a')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-a')
    answered(world)
    await loop.idle()
    expect(loop.getState().followed).toEqual({ board: null, task: null, prompt: null, run: 'r-file' })
  })

  test('a permission item of the opened run holds the card the same way, and lets go when answered', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Old words', run('r-a', 'scratch:1', { started_ms: 500 }))
    world.items = [permissionItem('q-a', 'r-a', 'scratch:1')]
    const loop = await pageOf(world)
    await loop.openItem('q-a')
    startFileRun(world, 'r-file')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-a')
    answered(world)
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-file')
  })

  test('a run started from the page holds the card while its own Review item waits', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    await loop.startRun('New prompt')
    await loop.idle()
    world.finish('r-1', 'q-1')
    world.announce('r-1')
    await loop.idle()
    startFileRun(world, 'r-file', 9_000)
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-1')
  })

  test('opening the item of A shows A, and a later sync keeps it', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Old words', run('r-a', 'scratch:1', { started_ms: 500 }))
    world.finish('r-a', 'q-a')
    world.addRun('b-1', fileRun('r-file', { started_ms: 8_000 }))
    const loop = await pageOf(world)
    expect(loop.getState().run?.id).toBe('r-file')
    await loop.openItem('q-a')
    expect(loop.getState().run?.id).toBe('r-a')
    world.announce('r-file')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-a')
    expect(loop.getState().followed).toMatchObject({ task: 'scratch:1', prompt: 'Old words' })
  })

  test('opening the item of a run with no task shows it, and a later sync keeps it', async () => {
    const world = oneBoard()
    world.addRun('b-1', fileRun('r-f1', { started_ms: 2_000 }))
    world.items = [{ ...permissionItem('q-f1', 'r-f1', 'unused'), task: null }]
    const loop = await pageOf(world)
    world.items = []
    startFileRun(world, 'r-f2')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-f2')
    world.items = [{ ...permissionItem('q-f1', 'r-f1', 'unused'), task: null }]
    world.owner.push({ method: 'queue.changed', params: { count: 1, added: ['q-f1'], removed: [] } })
    await loop.idle()
    await loop.openItem('q-f1')
    expect(loop.getState().run?.id).toBe('r-f1')
    world.announce('r-f2')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-f1')
  })

  test('an opened older run with no item waiting keeps the card until a newer run starts', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Old words', run('r-a', 'scratch:1', { started_ms: 500 }))
    world.finish('r-a', 'q-a')
    world.addRun('b-1', fileRun('r-file', { started_ms: 8_000 }))
    const loop = await pageOf(world)
    await loop.openItem('q-a')
    answered(world)
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-a')
    startFileRun(world, 'r-later', 9_000)
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-later')
  })

  test('the run followed keeps the card when its own item waits and no newer run started', async () => {
    const world = oneBoard()
    const loop = await following(world, true)
    world.announce('r-a')
    await loop.idle()
    expect(loop.getState().run?.id).toBe('r-a')
    expect(loop.getState().diff?.files).toHaveLength(1)
  })
})

describe('the connection', () => {
  test('a notice that the stream ended shows, and one that it came back clears', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    world.owner.push({ method: 'shell.connection', params: { state: 'lost' } })
    expect(loop.getState().connection).toBe('lost')
    world.owner.push({ method: 'shell.connection', params: { state: 'back' } })
    await loop.idle()
    expect(loop.getState().connection).toBe('live')
  })

  test('on its return the page reloads with run.list, run.get and queue.list', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Fix it', run('r-1', 'scratch:1'))
    const loop = await pageOf(world)
    world.owner.push({ method: 'shell.connection', params: { state: 'lost' } })
    const before = world.owner.calls.length
    world.owner.push({ method: 'shell.connection', params: { state: 'back' } })
    await loop.idle()
    const reloaded = world.owner.calls.slice(before).map((c) => c.method)
    expect(reloaded).toContain('run.list')
    expect(reloaded).toContain('run.get')
    expect(reloaded).toContain('queue.list')
  })

  test('what changed in the gap is shown after the return', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Fix it', run('r-1', 'scratch:1'))
    const loop = await pageOf(world)
    expect(loop.getState().run?.state).toEqual({ state: 'running' })
    world.owner.push({ method: 'shell.connection', params: { state: 'lost' } })
    // The daemon's log no longer holds this: the page never hears of it as an event.
    world.finish('r-1')
    world.owner.push({ method: 'shell.connection', params: { state: 'back' } })
    await loop.idle()
    expect(loop.getState().run?.state).toEqual({ state: 'ended', outcome: 'done' })
    expect(loop.getState().items.map((i) => i.kind)).toEqual(['review'])
    expect(loop.getState().diff?.files).toHaveLength(1)
  })

  test('a run that began in the gap is found by the reload', async () => {
    const world = oneBoard()
    const loop = await pageOf(world)
    expect(loop.getState().followed).toBeNull()
    world.owner.push({ method: 'shell.connection', params: { state: 'lost' } })
    world.seed('b-1', 'scratch:3', 'Started elsewhere', run('r-3', 'scratch:3'))
    world.owner.push({ method: 'shell.connection', params: { state: 'back' } })
    await loop.idle()
    expect(loop.getState().followed?.run).toBe('r-3')
  })

  test('a reload that fails says so and keeps what the page had', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'Fix it', run('r-1', 'scratch:1'))
    const loop = await pageOf(world)
    world.owner.handle('queue.list', () => {
      throw new OwnerError(-32603, 'the daemon is not running')
    })
    world.owner.push({ method: 'shell.connection', params: { state: 'back' } })
    await loop.idle()
    expect(loop.getState().problem).toBe('Could not reach Collide: the daemon is not running')
    expect(loop.getState().run?.id).toBe('r-1')
  })
})

describe('the follow-ups of a run on the review card (ts-0240-fu)', () => {
  const TASKS = '.collide/planning/epics/ep-006-wq-task-board/tasks'
  const privateOne = (id: string, title: string, run: string, body: string | null, over: Partial<TaskOutput> = {}) =>
    task(`plan:${id}`, title, 'ready', 'ready', {
      fields: { run, root: 'private' },
      path: `private:epics/ep-006-wq-task-board/tasks/${id}.md`,
      ...(body === null ? {} : { body }),
      version: `v-${id}`,
      ...over,
    })
  const parser = () =>
    privateOne(
      'ts-0301-bb',
      'The parser drops a comma',
      'r-1',
      '## Goal\n\nStop the parser dropping a comma.\n\n## Tests\n',
    )
  const flags = () => privateOne('ts-0303-dd', 'Name the flags', 'r-1', 'Plain words with no heading.\nA second line.')
  /** A plan item the run's branch added: its copy is in the run's workspace. */
  const docs = () =>
    task('plan:ts-0302-cc', 'Document the flags', 'ready', 'ready', {
      checkout: '/tmp/work/r-1',
      path: `${TASKS}/ts-0302-cc-document-the-flags.md`,
      body: '## Goal\n\nSay what each flag does.\n',
      version: 'v-ts-0302-cc',
    })
  const added = (path: string) => ({ path, status: 'added' as const, additions: 9, deletions: 0 })

  /** A board with a run that waits for review, and the plan items its listing holds. */
  function reviewOf(listing: TaskOutput[], files: ReturnType<typeof added>[] = []): TasksWorld {
    const world = new TasksWorld()
    world.listing = listing
    world.seed('b-alpha', 'scratch:1', 'Fix the typo', run('r-1', 'scratch:1'))
    world.finish('r-1')
    world.diffs.set('r-1', diff([{ path: 'src/a.ts', status: 'modified', additions: 3, deletions: 1 }, ...files]))
    return world
  }
  const unkeptOf = (loop: Loop) => loop.getState().followUps.filter((each) => each.where === 'private').length
  const summary = (loop: Loop) =>
    loop.getState().followUps.map((each) => [each.id, each.where, each.brief] as const)
  /** The `task.get` calls that ask for a copy in a checkout: the page's own read of its task has none. */
  const lookups = (world: World) =>
    (world.callsTo('task.get') as { id: string; checkout?: string }[]).filter((call) => call.checkout !== undefined)
  const calls = (world: World, ...methods: string[]) =>
    world.owner.calls.map((call) => call.method).filter((method) => methods.includes(method))

  test('lists a private follow-up and a plan item the branch adds, each with its description', async () => {
    const world = reviewOf([parser(), flags(), docs()], [added(`${TASKS}/ts-0302-cc-document-the-flags.md`)])
    const loop = await pageOf(world)
    expect(summary(loop)).toEqual([
      ['ts-0301-bb', 'private', 'Stop the parser dropping a comma.'],
      ['ts-0303-dd', 'private', 'Plain words with no heading.'],
      ['ts-0302-cc', 'branch', 'Say what each flag does.'],
    ])
    expect(loop.getState().followUpsProblem).toBeNull()
  })

  test('asks the daemon for the items of the run, and for the branch item in the run\'s workspace', async () => {
    const world = reviewOf([parser(), docs()], [added(`${TASKS}/ts-0302-cc-document-the-flags.md`)])
    await pageOf(world)
    const lists = world.callsTo('task.list') as { board: string; filter: string }[]
    const filter = 'has(fields.run) && fields.run in ["r-1"]'
    expect(lists.map((each) => [each.board, each.filter])).toEqual([['b-alpha', filter]])
    const lookup = { board: 'b-alpha', id: 'plan:ts-0302-cc', checkout: '/tmp/work/r-1' }
    expect(world.callsTo('task.get')).toContainEqual(lookup)
  })

  test('a run that left none has none, and no section follows from it', async () => {
    const loop = await pageOf(reviewOf([]))
    expect(loop.getState().followUps).toEqual([])
    expect(loop.getState().followUpsProblem).toBeNull()
  })

  test('an item of another run is not listed', async () => {
    const other = privateOne('ts-0304-ee', 'Another run\'s', 'r-9', null)
    const loop = await pageOf(reviewOf([parser(), other]))
    expect(summary(loop).map(([id]) => id)).toEqual(['ts-0301-bb'])
  })

  test('a file the branch adds that is not a plan item of the branch is not listed', async () => {
    const elsewhere = task('plan:ts-0001-aa', 'In your checkout only', 'ready', 'ready', {
      path: `${TASKS}/ts-0001-aa.md`,
    })
    const world = reviewOf(
      [elsewhere],
      [added('docs/readme.md'), added('docs/ts-0400-zz-notes.md'), added(`${TASKS}/ts-0001-aa.md`)],
    )
    const loop = await pageOf(world)
    expect(loop.getState().followUps).toEqual([])
    // Only a name that starts as a plan file's does is looked up.
    expect(lookups(world).map((call) => call.id)).toEqual(['plan:ts-0400-zz', 'plan:ts-0001-aa'])
  })

  test('a file the branch changes, and does not add, is not looked up', async () => {
    const world = reviewOf([docs()])
    world.diffs.set('r-1', diff([{ path: `${TASKS}/ts-0302-cc-document-the-flags.md`, status: 'modified' }]))
    const loop = await pageOf(world)
    expect(loop.getState().followUps).toEqual([])
    expect(lookups(world)).toEqual([])
  })

  test('a sent-back run lists the follow-ups of its earlier rounds, and not those of another branch', async () => {
    const world = reviewOf([
      parser(),
      privateOne('ts-0305-ff', 'Filed in round two', 'r-2', null),
      privateOne('ts-0306-gg', 'Filed on another branch', 'r-0', null),
    ])
    // The same task, the same workspace: a send-back is a new run of the work. r-0 is a run of the task on its own.
    world.addRun('b-alpha', run('r-0', 'scratch:1', { started_ms: 500, workspace: '/tmp/work/r-0' }))
    world.addRun('b-alpha', run('r-2', 'scratch:1', { started_ms: 6_000, workspace: '/tmp/work/r-1' }))
    world.finish('r-2', 'q-2')
    world.diffs.set('r-2', diff())
    const loop = await pageOf(world)
    expect(loop.getState().run?.id).toBe('r-2')
    expect(summary(loop).map(([id]) => id)).toEqual(['ts-0301-bb', 'ts-0305-ff'])
    expect((world.callsTo('task.list') as { filter: string }[]).map((c) => c.filter)).toEqual([
      'has(fields.run) && fields.run in ["r-2","r-1"]',
    ])
  })

  test('the fake-owner page\'s world for the browser spec lists its three, two of them private', async () => {
    const loop = await pageOf(WORLDS['run-follow-ups']!())
    expect(summary(loop).map(([id, where]) => `${id} ${where}`)).toEqual([
      'ts-0301-bb private',
      'ts-0303-dd private',
      'ts-0302-cc branch',
    ])
  })

  test('items are read only while a review waits on the run', async () => {
    const world = reviewOf([parser()])
    world.items = []
    const loop = await pageOf(world)
    expect(loop.getState().followUps).toEqual([])
    expect(world.callsTo('task.list')).toEqual([])
  })

  test('a daemon that cannot list them says why, and Accept asks nothing', async () => {
    const world = reviewOf([parser()])
    world.refuseList = 'the daemon is busy'
    const loop = await pageOf(world)
    expect(loop.getState().followUps).toEqual([])
    expect(loop.getState().followUpsProblem).toContain('the daemon is busy')
    await loop.accept('q-review')
    expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-review', answer: { type: 'accept' } }])
  })

  describe('Keep in the plan', () => {
    test('calls move with the id and the version read, as the person', async () => {
      const world = reviewOf([parser()])
      const loop = await pageOf(world)
      await loop.keepFollowUp('plan:ts-0301-bb')
      expect(world.callsTo('task.apply')).toEqual([
        { board: 'b-alpha', apply: { op: 'move', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb' } },
      ])
    })

    test('moves it to the shared root, and the line says where the file is', async () => {
      const loop = await pageOf(reviewOf([parser()]))
      await loop.keepFollowUp('plan:ts-0301-bb')
      expect(loop.getState().followUps.map((each) => [each.id, each.where, each.path])).toEqual([
        ['ts-0301-bb', 'kept', `${TASKS}/ts-0301-bb.md`],
      ])
      expect(loop.getState().refusal).toBeNull()
    })

    test('a refused move shows the daemon\'s words and changes nothing', async () => {
      const world = reviewOf([parser()])
      world.refuseMove = 'ts-0301-bb is in ep-009-zz, which is private: keep the epic first'
      const loop = await pageOf(world)
      await loop.keepFollowUp('plan:ts-0301-bb')
      expect(loop.getState().refusal).toBe('ts-0301-bb is in ep-009-zz, which is private: keep the epic first')
      expect(loop.getState().followUps.map((each) => each.where)).toEqual(['private'])
    })

    test('an item that changed since it was read says so, is read again and can be kept at once', async () => {
      const world = reviewOf([parser()])
      const loop = await pageOf(world)
      world.edit('plan:ts-0301-bb', { version: 'v-new' })
      await loop.keepFollowUp('plan:ts-0301-bb')
      expect(loop.getState().refusal).toBe(
        'ts-0301-bb changed since the page read it. It is read again: press Keep in the plan again.',
      )
      expect(loop.getState().followUps.map((each) => each.version)).toEqual(['v-new'])
      await loop.keepFollowUp('plan:ts-0301-bb')
      expect(loop.getState().followUps.map((each) => each.where)).toEqual(['kept'])
    })

    test('one that is not a follow-up of the card makes no call', async () => {
      const world = reviewOf([parser()])
      const loop = await pageOf(world)
      await loop.keepFollowUp('plan:ts-0999-zz')
      expect(world.callsTo('task.apply')).toEqual([])
    })
  })

  describe('Accept', () => {
    /** Two runs wait for review. The page shows one on its card; `elsewhere` is the other one's item. */
    async function twoReviews(follow: (card: string, other: string) => TaskOutput[]) {
      const world = new TasksWorld()
      world.seed('b-alpha', 'scratch:1', 'Fix the typo', run('r-1', 'scratch:1'))
      world.seed('b-alpha', 'scratch:2', 'Fix the link', run('r-2', 'scratch:2'))
      for (const [id, key] of [['r-1', 'scratch:1'], ['r-2', 'scratch:2']] as const) {
        world.setRun(id, { state: { state: 'ended', outcome: 'done' }, ended_ms: 5_000 })
        world.diffs.set(id, diff())
      }
      world.items = [reviewItem('q-1', 'r-1', 'scratch:1'), reviewItem('q-2', 'r-2', 'scratch:2')]
      // Which run takes the card is the page's choice: learn it, then open the page again with the items listed.
      const card = (await pageOf(world)).getState().followed!.run
      const other = card === 'r-1' ? 'r-2' : 'r-1'
      world.listing = follow(card, other)
      const loop = await pageOf(world)
      const itemOf = (runId: string) => (runId === 'r-1' ? 'q-1' : 'q-2')
      return { world, loop, card, other, cardItem: itemOf(card), otherItem: itemOf(other) }
    }
    const ownerOf = (id: string, run: string) =>
      privateOne(id, `Follow-up ${id}`, run, '## Goal\n\nDo it.\n')

    test('an accept the Desk asked for asks about the private follow-ups of its run first', async () => {
      const { world, loop, card } = await twoReviews((run) => [ownerOf('ts-0401-aa', run)])
      world.items = [...world.items, { ...confirmationItem('ask', 'scratch:1'), run: card }]
      await loop.refreshRuns()
      await loop.accept('ask')
      expect(loop.getState().askingAccept).toBe(true)
      expect(world.callsTo('queue.answer')).toEqual([])
    })

    test('Accept on another run\'s review ignores the card\'s private follow-ups and accepts it', async () => {
      const { world, loop, otherItem } = await twoReviews((card) => [ownerOf('ts-0401-aa', card)])
      expect(unkeptOf(loop)).toBe(1)
      await loop.accept(otherItem)
      expect(world.callsTo('queue.answer')).toEqual([{ item: otherItem, answer: { type: 'accept' } }])
    })

    test('Accept on another run\'s review asks about that run\'s own private follow-ups', async () => {
      const { world, loop, other, otherItem } = await twoReviews((_card, other) => [ownerOf('ts-0402-bb', other)])
      await loop.accept(otherItem)
      expect(world.callsTo('queue.answer')).toEqual([])
      expect(loop.getState().askingAccept).toBe(true)
      expect(loop.getState().followed?.run).toBe(other)
      expect(summary(loop).map(([id]) => id)).toEqual(['ts-0402-bb'])
    })
    test('with a private follow-up asks first, and sends nothing', async () => {
      const world = reviewOf([parser(), flags()])
      const loop = await pageOf(world)
      await loop.accept('q-review')
      expect(loop.getState().askingAccept).toBe(true)
      expect(calls(world, 'queue.answer', 'task.apply')).toEqual([])
    })

    test('asked twice still sends nothing', async () => {
      const world = reviewOf([parser()])
      const loop = await pageOf(world)
      await loop.accept('q-review')
      await loop.accept('q-review')
      expect(calls(world, 'queue.answer', 'task.apply')).toEqual([])
    })

    test('"Accept, leave them private" accepts and keeps nothing', async () => {
      const world = reviewOf([parser(), flags()])
      const loop = await pageOf(world)
      await loop.accept('q-review')
      await loop.acceptLeavingPrivate('q-review')
      expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-review', answer: { type: 'accept' } }])
      expect(world.callsTo('task.apply')).toEqual([])
    })

    test('"Keep them and accept" keeps each private one, then accepts', async () => {
      const world = reviewOf([parser(), flags()])
      const loop = await pageOf(world)
      await loop.accept('q-review')
      await loop.keepAndAccept('q-review')
      expect(calls(world, 'queue.answer', 'task.apply')).toEqual(['task.apply', 'task.apply', 'queue.answer'])
      const moves = world.callsTo('task.apply') as { apply: { id: string } }[]
      expect(moves.map((call) => call.apply.id)).toEqual(['plan:ts-0301-bb', 'plan:ts-0303-dd'])
      expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-review', answer: { type: 'accept' } }])
    })

    test('when a keep is refused nothing is accepted, and the words are shown', async () => {
      const world = reviewOf([parser(), flags()])
      world.refuseMove = 'the checkout is busy'
      const loop = await pageOf(world)
      await loop.keepAndAccept('q-review')
      expect(world.callsTo('queue.answer')).toEqual([])
      expect(loop.getState().refusal).toBe('the checkout is busy')
      expect(loop.getState().askingAccept).toBe(false)
    })

    test('"Cancel" makes no call and takes the question away', async () => {
      const world = reviewOf([parser()])
      const loop = await pageOf(world)
      await loop.accept('q-review')
      const before = world.owner.calls.length
      loop.cancelAccept()
      expect(loop.getState().askingAccept).toBe(false)
      expect(world.owner.calls.length).toBe(before)
    })

    test('with every follow-up kept accepts at once', async () => {
      const world = reviewOf([parser()])
      const loop = await pageOf(world)
      await loop.keepFollowUp('plan:ts-0301-bb')
      await loop.accept('q-review')
      expect(loop.getState().askingAccept).toBe(false)
      expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-review', answer: { type: 'accept' } }])
    })

    test('with only plan items of the branch accepts at once', async () => {
      const world = reviewOf([docs()], [added(`${TASKS}/ts-0302-cc-document-the-flags.md`)])
      const loop = await pageOf(world)
      await loop.accept('q-review')
      expect(world.callsTo('queue.answer')).toEqual([{ item: 'q-review', answer: { type: 'accept' } }])
    })

    test('a confirmation in the Queue is accepted at once, whatever the card holds', async () => {
      const world = reviewOf([parser()])
      world.items = [...world.items, confirmationItem('confirm-1', 'plan:ts-0001-aa')]
      const loop = await pageOf(world)
      await loop.accept('confirm-1')
      expect(world.callsTo('queue.answer')).toEqual([{ item: 'confirm-1', answer: { type: 'accept' } }])
    })

    test('the question about discarding goes when Accept asks its own', async () => {
      const world = reviewOf([parser()])
      const loop = await pageOf(world)
      await loop.discard('q-review')
      await loop.accept('q-review')
      expect(loop.getState().confirmingDiscard).toBe(false)
      expect(loop.getState().askingAccept).toBe(true)
    })

    test('the question goes when discard asks its own', async () => {
      const world = reviewOf([parser()])
      const loop = await pageOf(world)
      await loop.accept('q-review')
      await loop.discard('q-review')
      expect(loop.getState().askingAccept).toBe(false)
    })
  })
})

describe('switching runs keeps the queue and open row steady', () => {
  test('selectRun never clears items or flashes run to null', async () => {
    const world = oneBoard()
    world.seed('b-1', 'scratch:1', 'First', run('r-1', 'scratch:1', { started_ms: 1_000 }))
    world.seed('b-1', 'scratch:2', 'Second', run('r-2', 'scratch:2', { started_ms: 2_000 }))
    world.items = [permissionItem('q-1', 'r-1', 'scratch:1'), reviewItem('q-2', 'r-2', 'scratch:2')]
    const loop = await pageOf(world)
    loop.holdChosen(true)
    const snapshots: { items: number; run: string | null }[] = []
    const stop = loop.subscribe(() => {
      const s = loop.getState()
      snapshots.push({ items: s.items.length, run: s.run?.id ?? null })
    })
    await loop.selectRun('r-2')
    stop()
    expect(snapshots.length).toBeGreaterThan(0)
    expect(snapshots.every((s) => s.items === 2)).toBe(true)
    expect(snapshots.every((s) => s.run !== null)).toBe(true)
    expect(loop.getState().run?.id).toBe('r-2')
  })

  test('selectRun opens a listed run immediately before run.get resolves, and looks up its own board first', async () => {
    const world = new World()
    world.boards = [board('b-1', '/work/other'), board('b-2', '/work/target')]
    world.seed('b-2', 'scratch:1', 'First', run('r-1', 'scratch:1', { board: 'b-2', started_ms: 1_000 }))
    world.seed('b-2', 'scratch:2', 'Second', run('r-2', 'scratch:2', { board: 'b-2', started_ms: 2_000 }))
    const loop = await pageOf(world)
    loop.holdChosen(true)
    const callsBefore = world.owner.calls.filter((c) => c.method === 'task.get').length
    const pending = loop.selectRun('r-2')
    // Expanded synchronously before RPC round-trips complete.
    expect(loop.getState().run?.id).toBe('r-2')
    expect(loop.getState().followed?.run).toBe('r-2')
    await pending
    const taskGets = world.owner.calls.filter((c) => c.method === 'task.get').slice(callsBefore)
    expect((taskGets[0]?.params as { board?: string })?.board).toBe('b-2')
  })
})
