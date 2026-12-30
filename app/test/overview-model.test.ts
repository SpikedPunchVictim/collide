import { describe, expect, test } from 'vitest'
import { longestWaiting, modelWords, overviewSections, runModels } from '../src/overview/model.ts'
import { QUIET_MS, isQuiet, runWorks, workingTasks } from '../src/runs/working.ts'
import { board, permissionItem, run } from './support/loop-world.ts'

const NOW = 100 * 60_000
const boards = [board('b-1', '/work/alpha'), board('b-2', '/work/beta')]
const paused = { state: 'paused', cause: 'ask_human' } as const
const going = (id: string, on: string, startedMs: number) =>
  run(id, 'plan:a', { board: on, state: { state: 'running' }, started_ms: startedMs, last_output_ms: NOW })
const over = (id: string, on: string, startedMs: number) =>
  run(id, 'plan:a', { board: on, state: { state: 'failed' }, started_ms: startedMs })
const ask = (id: string, runId: string, since: number) => ({ ...permissionItem(id, runId, 'plan:a'), since_ms: since })

describe('the model of a run', () => {
  const phase = (model: string | null) => ({ phase: 'p', instances: [{ model }] })
  const models = (state: object, ...of: (string | null)[]) =>
    runModels({ state, phases: of.map(phase) } as unknown as Parameters<typeof runModels>[0])

  test('a run that goes has the one it is on, and one that is over has each it used, once', () => {
    expect(models({ state: 'running' }, 'a-1', 'b-2', null)).toEqual(['b-2'])
    expect(models(paused, 'a-1', 'b-2')).toEqual(['b-2'])
    expect(models({ state: 'failed' }, 'a-1', 'b-2', 'a-1')).toEqual(['a-1', 'b-2'])
    expect(models({ state: 'running' }, null)).toEqual([])
  })

  test.each([
    ['claude-sonnet-5-6', 'Claude Sonnet 5.6'],
    ['claude-haiku-5-5-20260801', 'Claude Haiku 5.5'],
    ['gemini-3-pro', 'Gemini 3 Pro'],
    ['some.model', 'Some.model'],
  ])('%s reads as %s', (id, words) => expect(modelWords(id)).toBe(words))
})

describe('the sections of the Overview', () => {
  test('each open board has one, in order, with its own runs, and a board with none is kept', () => {
    const sections = overviewSections(boards, [going('r-1', 'b-1', 1)], [], NOW)
    expect(sections.map((each) => [each.name, each.runs.length])).toEqual([
      ['alpha', 1],
      ['beta', 0],
    ])
  })

  test('runs that need the person come first, the longest wait at the top, then those going, then those over', () => {
    const waits = (id: string) => run(id, 'plan:a', { board: 'b-1', state: paused })
    const runs = [over('r-over', 'b-1', 9), going('r-old', 'b-1', 1), going('r-new', 'b-1', 5), waits('r-w1'), waits('r-w2')]
    const [alpha] = overviewSections(boards, runs, [ask('q-1', 'r-w1', 50), ask('q-2', 'r-w2', 20)], NOW)
    expect(alpha!.runs.map((each) => each.run.id)).toEqual(['r-w2', 'r-w1', 'r-new', 'r-old', 'r-over'])
    expect(alpha!.waiting).toBe(2)
  })

  test('nothing that waits is left out: a run of no open board, and an item whose run is not listed', () => {
    const sections = overviewSections(boards, [going('r-1', 'gone', 1)], [ask('q-9', 'r-unlisted', 1)], NOW)
    const last = sections.at(-1)!
    expect([last.name, last.runs.length, last.items.length, last.waiting]).toEqual(['No project', 1, 1, 1])
  })

  test('a source that could not be checked is in the section of its board', () => {
    const item = { ...ask('source-check:b-2:github', '', 1), run: undefined, kind: 'source_check' as const, source: 'github' }
    expect(overviewSections(boards, [], [item], NOW).map((each) => each.items.length)).toEqual([0, 1])
  })

  test('a questions_keep item is in the section of its board, not No project', () => {
    const item = {
      ...ask('questions-keep:b-2:plain', '', 1),
      run: undefined,
      kind: 'questions_keep' as const,
      source: 'plain',
      tokens: ['notes', 'items', 'local', 'none'],
      answers: ['text' as const],
    }
    const sections = overviewSections(boards, [], [item], NOW)
    expect(sections.map((each) => [each.name, each.items.length])).toEqual([
      ['alpha', 0],
      ['beta', 1],
    ])
  })
})

describe('a quiet run', () => {
  test('is one that runs and has written nothing for the time', () => {
    const at = (ms: number) => run('r', 'plan:a', { state: { state: 'running' }, last_output_ms: ms })
    expect([isQuiet(at(NOW - QUIET_MS), NOW), isQuiet(at(NOW - QUIET_MS + 1), NOW)]).toEqual([true, false])
  })

  test('is never one that waits for the person', () => {
    expect(isQuiet(run('r', 'plan:a', { state: paused, last_output_ms: 0 }), NOW)).toBe(false)
  })
})

test('the item that has waited longest is next, and with none there is none', () => {
  expect(longestWaiting([ask('q-1', 'r', 9), ask('q-2', 'r', 3)])?.id).toBe('q-2')
  expect(longestWaiting([])).toBeNull()
})

test('a card of no run is never next', () => {
  const card = { ...ask('source-check:b-2:github', '', 1), run: undefined, kind: 'source_check' as const }
  expect(longestWaiting([card])).toBeNull()
  expect(longestWaiting([card, ask('q-1', 'r', 9)])?.id).toBe('q-1')
})

describe('what moves its border', () => {
  test('a run that works, and not one that waits, asks, is quiet or is over', () => {
    const works = going('r-1', 'b-1', NOW)
    expect(runWorks(works, [], NOW)).toBe(true)
    expect(runWorks(works, [permissionItem('q-1', 'r-1', 'plan:a')], NOW)).toBe(false)
    expect(runWorks({ ...works, state: paused }, [], NOW)).toBe(false)
    expect(runWorks({ ...works, last_output_ms: NOW - QUIET_MS }, [], NOW)).toBe(false)
    expect(runWorks(over('r-2', 'b-1', 1), [], NOW)).toBe(false)
  })

  test("the task of a run on the board shown, and not of another board's", () => {
    const runs = [going('r-1', 'b-1', NOW)]
    expect([...workingTasks('b-1', runs, [], NOW)]).toEqual(['plan:a'])
    expect([...workingTasks('b-2', runs, [], NOW)]).toEqual([])
    expect([...workingTasks(null, runs, [], NOW)]).toEqual([])
  })
})
