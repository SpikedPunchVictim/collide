// Follow-ups Task flow (ts-0390-zc; 0.10, Task flow): reducer tests per answer (Keep, Fold into…, Carry, Dismiss,
// Resolve), loop controller tests verifying exact RPC payloads, folded-after-start diffing, and view render tests for
// suggestions, batch checkboxes, question options, and Re-prompt with the answer.
import { Fragment, isValidElement, type ReactElement, type ReactNode } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, test, vi } from 'vitest'

// Minimal hook harness scoped to tests that drive Queue's inline/batch forms interactively without jsdom.
// When `activeHarness` is null, `useState` and `useMemo` pass straight through to React (e.g. renderToStaticMarkup).
interface HookSlot {
  value: unknown
  deps?: readonly unknown[]
}
interface Harness {
  slots: Map<string, HookSlot[]>
  currentPath: string
  cursor: number
}
let activeHarness: Harness | null = null

vi.mock('react', async (importOriginal) => {
  const actual = await importOriginal<typeof import('react')>()
  return {
    ...actual,
    useState<T>(init: T | (() => T)) {
      if (activeHarness === null) return actual.useState(init)
      const h = activeHarness
      const path = h.currentPath
      const index = h.cursor++
      let list = h.slots.get(path)
      if (list === undefined) {
        list = []
        h.slots.set(path, list)
      }
      if (index >= list.length) {
        const initial = typeof init === 'function' ? (init as () => T)() : init
        list.push({ value: initial })
      }
      const slot = list[index]!
      const setState = (next: T | ((prev: T) => T)) => {
        slot.value = typeof next === 'function' ? (next as (prev: T) => T)(slot.value as T) : next
      }
      return [slot.value as T, setState] as const
    },
    useMemo<T>(factory: () => T, deps: readonly unknown[]) {
      if (activeHarness === null) return actual.useMemo(factory, deps)
      const h = activeHarness
      const path = h.currentPath
      const index = h.cursor++
      let list = h.slots.get(path)
      if (list === undefined) {
        list = []
        h.slots.set(path, list)
      }
      const prev = list[index]
      const changed =
        prev === undefined ||
        prev.deps === undefined ||
        prev.deps.length !== deps.length ||
        deps.some((d, i) => !Object.is(d, prev.deps![i]))
      if (changed) {
        const value = factory()
        list[index] = { value, deps }
        return value
      }
      return prev.value as T
    },
  }
})
import { Queue, type QueueActions } from '../src/loop/Queue.tsx'
import { parseBudget } from '../src/loop/budget.ts'
import {
  batchSelection,
  carryInPlan,
  foldInPlan,
  foldedAfterStart,
  isOpenFollowUp,
  isTaskFollowUp,
  parseFoldLines,
  parseSuggest,
  unkept,
} from '../src/loop/follow-ups.ts'
import { createLoop } from '../src/loop/loop.ts'
import { initialLoopState, loopReducer } from '../src/loop/state.ts'
import type { FollowUp } from '../src/loop/types.ts'
import { formatQuestionReprompt } from '../src/loop/words.ts'
import type { TaskApplyParamsInput, TaskApplyResultOutput, TaskOutput } from '../src/owner/generated.ts'
import { board, diff, reviewItem, run } from './support/loop-world.ts'
import { PLAN, TasksWorld, task } from './support/tasks-world.ts'

const TASKS = '.collide/planning/epics/ep-006-wq-task-board/tasks'
const RUN_TASK = 'plan:ts-0002-bb'
const OTHER_TASK = 'ts-0009-zz'

const none = async () => {}
const ok = async () => true
const noopActions: QueueActions = {
  allowOnce: none,
  deny: none,
  allowHostForRun: none,
  allowHostForPhase: none,
  denyHost: none,
  accept: none,
  acceptLeavingPrivate: none,
  keepAndAccept: none,
  cancelAccept: () => {},
  keepFollowUp: none,
  foldFollowUp: ok,
  carryFollowUp: none,
  dismissFollowUp: ok,
  answerFollowUps: ok,
  resolveFollowUpQuestion: async () => null,
  dismiss: none,
  retry: none,
  reprompt: none,
  discard: none,
  keep: () => {},
  pickFile: none,
  openItem: none,
  dismissRefusal: () => {},
}

function privateTask(id: string, title: string, over: Partial<FollowUp> = {}): FollowUp {
  return {
    key: `plan:${id}`,
    id,
    title,
    brief: `Goal of ${id}.`,
    where: 'private',
    path: `private:epics/ep-006-wq-task-board/tasks/${id}.md`,
    version: `v-${id}`,
    kind: 'task',
    status: 'ready',
    category: 'ready',
    ...over,
  }
}

function privateQuestion(id: string, title: string, over: Partial<FollowUp> = {}): FollowUp {
  return {
    key: `plan:${id}`,
    id,
    title,
    brief: `Question for ${id}.`,
    where: 'private',
    path: `private:epics/ep-006-wq-task-board/questions/${id}.md`,
    version: `v-${id}`,
    kind: 'question',
    status: 'open',
    category: 'ready',
    options: ['File', 'Memory'],
    recommended: 'File',
    ...over,
  }
}

/** A TasksWorld that handles `move`, `fold`, `link`, `setStatus`, and `resolve` like `collide/plan`. */
class TaskFlowWorld extends TasksWorld {
  refuseFold: string | null = null
  refuseDismiss: string | null = null
  refuseResolve: string | null = null
  refuseLink: string | null = null

  protected override getTask(params: { board: string; id: string; checkout?: string | null }) {
    const checkout = params.checkout ?? '/work/alpha'
    const match = this.listing.find(
      (each) => each.key === params.id && (each.checkout ?? '/work/alpha') === checkout,
    )
    if (match === undefined) return super.getTask(params)
    return {
      task: match,
      ambiguous: [],
      copies: [],
      collisions: [],
      links: [],
      runs: params.checkout == null ? [...(this.tasksOf(params.board).get(params.id)?.runs ?? [])] : [],
    }
  }

  protected override applyTask(params: TaskApplyParamsInput): TaskApplyResultOutput {
    const { op, id, args = {}, version } = params.apply
    if (op === 'move') return super.applyTask(params)
    const found = this.listing.find((each) => each.key === id && (each.checkout ?? '/work/alpha') === '/work/alpha')
    if (found === undefined) return { result: { outcome: 'refused', message: `there is no item ${id}` } }
    if (version !== undefined && version !== found.version) {
      return { result: { outcome: 'conflict', current: found } }
    }
    if (op === 'fold') {
      if (this.refuseFold !== null) return { result: { outcome: 'refused', message: this.refuseFold } }
      const into = String((args as { into?: string }).into ?? '')
      const updated: TaskOutput = {
        ...found,
        state: { status: 'dropped', category: 'dropped' },
        links: [...found.links, { type: 'folded-into', to: into }],
        fields: { ...found.fields, reason: `folded into ${into}` },
        version: `${found.version}-folded`,
      }
      this.listing = this.listing.map((each) => (each === found ? updated : each))
      return { result: { outcome: 'ok', files: [], items: [], task: updated, version: updated.version } }
    }
    if (op === 'link') {
      if (this.refuseLink !== null) return { result: { outcome: 'refused', message: this.refuseLink } }
      const { type, to } = args as { type: string; to: string }
      const updated: TaskOutput = {
        ...found,
        links: [...found.links, { type, to }],
        version: `${found.version}-linked`,
      }
      this.listing = this.listing.map((each) => (each === found ? updated : each))
      return { result: { outcome: 'ok', files: [], items: [], task: updated, version: updated.version } }
    }
    if (op === 'setStatus') {
      if (this.refuseDismiss !== null) return { result: { outcome: 'refused', message: this.refuseDismiss } }
      const { status, reason } = args as { status: string; reason?: string }
      const fields = reason === undefined ? found.fields : { ...found.fields, reason }
      const category = status === 'dropped' ? 'dropped' : found.state.category
      const updated: TaskOutput = {
        ...found,
        state: { status, category },
        fields,
        version: `${found.version}-status`,
      }
      this.listing = this.listing.map((each) => (each === found ? updated : each))
      return { result: { outcome: 'ok', files: [], items: [], task: updated, version: updated.version } }
    }
    if (op === 'resolve') {
      if (this.refuseResolve !== null) return { result: { outcome: 'refused', message: this.refuseResolve } }
      const choice = String((args as { choice?: string }).choice ?? '')
      const { root: _root, ...fields } = found.fields
      const path = `.collide/planning/epics/ep-006-wq-task-board/questions/${found.id}.md`
      const updated: TaskOutput = {
        ...found,
        state: { status: 'resolved', category: 'done' },
        fields,
        path,
        body: `## Question\n\nPick one.\n\n## Decision\n\n${choice}\n`,
        version: `${found.version}-resolved`,
      }
      this.listing = this.listing.map((each) => (each === found ? updated : each))
      return { result: { outcome: 'ok', files: [path], items: [], task: updated, version: updated.version } }
    }
    return super.applyTask(params)
  }
}

describe('parseSuggest and fold-line diffing', () => {
  test('parses the four valid forms and rejects others', () => {
    expect(parseSuggest('keep')).toEqual({ kind: 'keep' })
    expect(parseSuggest('carry')).toEqual({ kind: 'carry' })
    expect(parseSuggest('dismiss')).toEqual({ kind: 'dismiss' })
    expect(parseSuggest('fold:ts-0194-fo')).toEqual({ kind: 'fold', into: 'ts-0194-fo' })
    expect(parseSuggest('maybe')).toBeNull()
    expect(parseSuggest('')).toBeNull()
    expect(parseSuggest(null)).toBeNull()
  })

  test('detects only fold lines added to ## Success criteria after start', () => {
    const startBody = [
      '## Goal',
      '',
      'Do the work.',
      '',
      '## Success criteria',
      '',
      '- Original criterion',
      '- (folded in 2026-12-30) ts-0100-aa: Earlier fold',
      '',
    ].join('\n')
    const mainBody = [
      '## Goal',
      '',
      'Do the work.',
      '',
      '## Success criteria',
      '',
      '- Original criterion',
      '- (folded in 2026-12-30) ts-0100-aa: Earlier fold',
      '- (folded in 2026-12-31) ts-0200-bb: New fold during run',
      '',
      '## Notes',
      '',
      '- (folded in 2026-12-31) ts-0300-cc: Not under Success criteria',
      '',
    ].join('\n')
    expect(parseFoldLines(mainBody).map((each) => each.id)).toEqual(['ts-0100-aa', 'ts-0200-bb'])
    expect(foldedAfterStart(mainBody, startBody)).toEqual([
      {
        line: '- (folded in 2026-12-31) ts-0200-bb: New fold during run',
        date: '2026-12-31',
        id: 'ts-0200-bb',
        title: 'New fold during run',
      },
    ])
    // Without a baseline copy, nothing is falsely flagged.
    expect(foldedAfterStart(mainBody, null)).toEqual([])
  })
})

describe('loopReducer follow-up answers', () => {
  const baseState = (followUps: readonly FollowUp[], askingAccept = true) => ({
    ...initialLoopState(),
    followUps,
    askingAccept,
  })

  test('keep moves the item to kept and clears askingAccept when none remain open and private', () => {
    const next = loopReducer(baseState([privateTask('ts-0301-bb', 'One')]), {
      type: 'follow_up_answered',
      key: 'plan:ts-0301-bb',
      answer: { kind: 'keep' },
      path: `${TASKS}/ts-0301-bb.md`,
    })
    expect(next.followUps[0]).toMatchObject({ where: 'kept', path: `${TASKS}/ts-0301-bb.md` })
    expect(unkept(next.followUps)).toBe(0)
    expect(next.askingAccept).toBe(false)
  })

  test('fold marks the item dropped with foldedInto and reason, and stops counting it as unkept', () => {
    const next = loopReducer(baseState([privateTask('ts-0301-bb', 'One')]), {
      type: 'follow_up_answered',
      key: 'plan:ts-0301-bb',
      answer: { kind: 'fold', into: 'ts-0002-bb' },
    })
    expect(next.followUps[0]).toMatchObject({
      where: 'private',
      status: 'dropped',
      category: 'dropped',
      foldedInto: 'ts-0002-bb',
      reason: 'folded into ts-0002-bb',
    })
    expect(isOpenFollowUp(next.followUps[0]!)).toBe(false)
    expect(unkept(next.followUps)).toBe(0)
    expect(next.askingAccept).toBe(false)
  })

  test('carry moves the item to kept and clears askingAccept when last open private item', () => {
    const next = loopReducer(baseState([privateTask('ts-0301-bb', 'One')]), {
      type: 'follow_up_answered',
      key: 'plan:ts-0301-bb',
      answer: { kind: 'carry' },
      path: `${TASKS}/ts-0301-bb.md`,
    })
    expect(next.followUps[0]).toMatchObject({ where: 'kept', path: `${TASKS}/ts-0301-bb.md` })
    expect(unkept(next.followUps)).toBe(0)
    expect(next.askingAccept).toBe(false)
  })

  test('dismiss marks the item dropped with optional reason and keeps it private', () => {
    const withReason = loopReducer(baseState([privateTask('ts-0301-bb', 'One')]), {
      type: 'follow_up_answered',
      key: 'plan:ts-0301-bb',
      answer: { kind: 'dismiss', reason: 'out of scope' },
    })
    expect(withReason.followUps[0]).toMatchObject({
      where: 'private',
      status: 'dropped',
      category: 'dropped',
      reason: 'out of scope',
    })
    expect(withReason.askingAccept).toBe(false)

    const withoutReason = loopReducer(baseState([privateTask('ts-0301-bb', 'One')]), {
      type: 'follow_up_answered',
      key: 'plan:ts-0301-bb',
      answer: { kind: 'dismiss', reason: '   ' },
    })
    expect(withoutReason.followUps[0]).toMatchObject({
      where: 'private',
      status: 'dropped',
      category: 'dropped',
      reason: null,
    })
    expect(withoutReason.askingAccept).toBe(false)
  })

  test('question_answered resolves the question, records the decision, and keeps it', () => {
    const next = loopReducer(baseState([privateQuestion('qu-0305-ee', 'Which backend?')]), {
      type: 'question_answered',
      key: 'plan:qu-0305-ee',
      answer: 'File',
      path: '.collide/planning/epics/ep-006-wq-task-board/questions/qu-0305-ee.md',
    })
    expect(next.followUps[0]).toMatchObject({
      where: 'kept',
      status: 'resolved',
      category: 'done',
      decision: 'File',
    })
    expect(next.askingAccept).toBe(false)
  })

  test('askingAccept stays true while another open private follow-up remains', () => {
    const next = loopReducer(
      baseState([privateTask('ts-0301-bb', 'One'), privateTask('ts-0302-cc', 'Two')]),
      {
        type: 'follow_up_answered',
        key: 'plan:ts-0301-bb',
        answer: { kind: 'dismiss' },
      },
    )
    expect(unkept(next.followUps)).toBe(1)
    expect(next.askingAccept).toBe(true)
  })
})

describe('loop controller Task flow operations', () => {
  async function openPlanReview(extra: TaskOutput[] = []) {
    const world = new TaskFlowWorld()
    world.boards = [board('b-alpha', '/work/alpha')]
    world.sources = [PLAN]
    const mainTask = task(RUN_TASK, 'Main work', 'review', 'review', {
      path: `${TASKS}/ts-0002-bb.md`,
      body: '## Success criteria\n\n- (folded in 2026-12-31) ts-0999-aa: Folded live\n',
      version: 'v-main',
    })
    const wsTask = task(RUN_TASK, 'Main work', 'ready', 'ready', {
      checkout: '/tmp/work/r-1',
      path: `${TASKS}/ts-0002-bb.md`,
      body: '## Success criteria\n\n- Original\n',
      version: 'v-ws',
    })
    const otherTask = task(`plan:${OTHER_TASK}`, 'Other task', 'ready', 'ready', {
      path: `${TASKS}/${OTHER_TASK}.md`,
      version: 'v-other',
    })
    world.listing = [mainTask, wsTask, otherTask, ...extra]
    world.seed('b-alpha', RUN_TASK, 'Main work', run('r-1', RUN_TASK))
    world.finish('r-1', 'q-review')
    world.diffs.set('r-1', diff())
    const loop = createLoop(world.owner)
    await loop.open()
    await loop.idle()
    return { world, loop }
  }

  const filed = (id: string, title: string, over: Partial<TaskOutput> = {}) =>
    task(`plan:${id}`, title, 'ready', 'ready', {
      fields: { run: 'r-1', root: 'private', ...(over.fields ?? {}) },
      path: `private:epics/ep-006-wq-task-board/tasks/${id}.md`,
      body: `## Goal\n\nGoal of ${id}.\n`,
      version: `v-${id}`,
      ...over,
    })

  test('detects folded line added to the live run task after start', async () => {
    const { loop } = await openPlanReview()
    expect(loop.getState().foldedAfterStart).toEqual([
      {
        line: '- (folded in 2026-12-31) ts-0999-aa: Folded live',
        date: '2026-12-31',
        id: 'ts-0999-aa',
        title: 'Folded live',
      },
    ])
  })

  test('foldFollowUp writes fold and links carries from the run task to the target', async () => {
    const { world, loop } = await openPlanReview([filed('ts-0301-bb', 'Fold me')])
    await loop.foldFollowUp('plan:ts-0301-bb', OTHER_TASK)
    expect(world.callsTo('task.apply')).toEqual([
      {
        board: 'b-alpha',
        apply: { op: 'fold', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb', args: { into: OTHER_TASK } },
      },
      {
        board: 'b-alpha',
        apply: { op: 'link', id: RUN_TASK, version: 'v-main', args: { type: 'carries', to: OTHER_TASK } },
      },
    ])
    expect(loop.getState().followUps[0]).toMatchObject({
      category: 'dropped',
      foldedInto: OTHER_TASK,
      reason: `folded into ${OTHER_TASK}`,
    })
  })

  test('foldFollowUp into the run task itself skips self-carries link', async () => {
    const { world, loop } = await openPlanReview([filed('ts-0301-bb', 'Fold into self')])
    await loop.foldFollowUp('plan:ts-0301-bb', 'ts-0002-bb')
    expect(world.callsTo('task.apply')).toEqual([
      {
        board: 'b-alpha',
        apply: { op: 'fold', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb', args: { into: 'ts-0002-bb' } },
      },
    ])
  })

  test('carryFollowUp keeps the item and links carries from the run task', async () => {
    const { world, loop } = await openPlanReview([filed('ts-0301-bb', 'Carry me')])
    await loop.carryFollowUp('plan:ts-0301-bb')
    expect(world.callsTo('task.apply')).toEqual([
      { board: 'b-alpha', apply: { op: 'move', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb' } },
      {
        board: 'b-alpha',
        apply: { op: 'link', id: RUN_TASK, version: 'v-main', args: { type: 'carries', to: 'ts-0301-bb' } },
      },
    ])
    expect(loop.getState().followUps[0]?.where).toBe('kept')
  })

  test('dismissFollowUp writes setStatus dropped with reason or without one', async () => {
    const { world, loop } = await openPlanReview([
      filed('ts-0301-bb', 'Dismiss with reason'),
      filed('ts-0302-cc', 'Dismiss without reason'),
    ])
    await loop.dismissFollowUp('plan:ts-0301-bb', 'not needed')
    await loop.dismissFollowUp('plan:ts-0302-cc')
    expect(world.callsTo('task.apply')).toEqual([
      {
        board: 'b-alpha',
        apply: {
          op: 'setStatus',
          id: 'plan:ts-0301-bb',
          version: 'v-ts-0301-bb',
          args: { status: 'dropped', reason: 'not needed' },
        },
      },
      {
        board: 'b-alpha',
        apply: {
          op: 'setStatus',
          id: 'plan:ts-0302-cc',
          version: 'v-ts-0302-cc',
          args: { status: 'dropped' },
        },
      },
    ])
    expect(unkept(loop.getState().followUps)).toBe(0)
  })

  test('answerFollowUps answers several follow-ups at once', async () => {
    const { world, loop } = await openPlanReview([
      filed('ts-0301-bb', 'One'),
      filed('ts-0302-cc', 'Two'),
    ])
    await loop.answerFollowUps(['plan:ts-0301-bb', 'plan:ts-0302-cc'], { kind: 'keep' })
    expect(world.callsTo('task.apply')).toEqual([
      { board: 'b-alpha', apply: { op: 'move', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb' } },
      { board: 'b-alpha', apply: { op: 'move', id: 'plan:ts-0302-cc', version: 'v-ts-0302-cc' } },
    ])
    expect(loop.getState().followUps.map((each) => each.where)).toEqual(['kept', 'kept'])
  })

  test('batchSelection separates all open private follow-ups from task-only targets', () => {
    const t1 = privateTask('ts-0301-bb', 'One')
    const q1 = privateQuestion('qu-0305-ee', 'Which backend?')
    const t2 = privateTask('ts-0302-cc', 'Two')
    const mixed = [t1, q1, t2]
    expect(isTaskFollowUp(t1)).toBe(true)
    expect(isTaskFollowUp(q1)).toBe(false)
    expect(batchSelection(mixed, mixed.map((each) => each.key))).toEqual({
      activeSelected: ['plan:ts-0301-bb', 'plan:qu-0305-ee', 'plan:ts-0302-cc'],
      selectedTaskKeys: ['plan:ts-0301-bb', 'plan:ts-0302-cc'],
    })
    expect(batchSelection(mixed, ['plan:qu-0305-ee'])).toEqual({
      activeSelected: ['plan:qu-0305-ee'],
      selectedTaskKeys: [],
    })
  })

  test('carryInPlan and foldInPlan refuse a question before calling task.apply', async () => {
    const q = filed('qu-0305-ee', 'Which backend?', {
      kind: 'question',
      state: { status: 'open', category: 'ready' },
      path: 'private:epics/ep-006-wq-task-board/questions/qu-0305-ee.md',
      body: '## Question\n\nPick one.\n',
      fields: { run: 'r-1', root: 'private', options: ['Memory', 'File'], recommended: 'File' },
    })
    const { world } = await openPlanReview([q])
    const qFollowUp = privateQuestion('qu-0305-ee', 'Which backend?')
    expect(await carryInPlan(world.owner, 'b-alpha', qFollowUp, RUN_TASK)).toBe(
      'qu-0305-ee is not a task; only tasks can be carried.',
    )
    expect(await foldInPlan(world.owner, 'b-alpha', qFollowUp, OTHER_TASK, RUN_TASK)).toBe(
      'qu-0305-ee is not a task; only tasks can be folded.',
    )
    expect(world.callsTo('task.apply')).toEqual([])
  })

  test('answerFollowUps with mixed tasks and a question skips the question for fold and carry, and keeps both', async () => {
    const q = filed('qu-0305-ee', 'Which backend?', {
      kind: 'question',
      state: { status: 'open', category: 'ready' },
      path: 'private:epics/ep-006-wq-task-board/questions/qu-0305-ee.md',
      body: '## Question\n\nPick one.\n',
      fields: { run: 'r-1', root: 'private', options: ['Memory', 'File'], recommended: 'File' },
    })

    // Batch fold skips the question and folds both tasks without aborting mid-batch.
    const foldCase = await openPlanReview([
      filed('ts-0301-bb', 'One'),
      q,
      filed('ts-0302-cc', 'Two'),
    ])
    await foldCase.loop.answerFollowUps(
      ['plan:ts-0301-bb', 'plan:qu-0305-ee', 'plan:ts-0302-cc'],
      { kind: 'fold', into: OTHER_TASK },
    )
    expect(foldCase.world.callsTo('task.apply')).toEqual([
      {
        board: 'b-alpha',
        apply: { op: 'fold', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb', args: { into: OTHER_TASK } },
      },
      {
        board: 'b-alpha',
        apply: { op: 'link', id: RUN_TASK, version: 'v-main', args: { type: 'carries', to: OTHER_TASK } },
      },
      {
        board: 'b-alpha',
        apply: { op: 'fold', id: 'plan:ts-0302-cc', version: 'v-ts-0302-cc', args: { into: OTHER_TASK } },
      },
      {
        board: 'b-alpha',
        apply: { op: 'link', id: RUN_TASK, version: 'v-main-linked', args: { type: 'carries', to: OTHER_TASK } },
      },
    ])
    expect(foldCase.loop.getState().refusal).toBeNull()
    expect(foldCase.loop.getState().followUps.find((each) => each.id === 'qu-0305-ee')).toMatchObject({
      where: 'private',
      status: 'open',
      category: 'ready',
    })

    // Batch carry skips the question and carries only the task.
    const carryCase = await openPlanReview([filed('ts-0301-bb', 'One'), q])
    await carryCase.loop.answerFollowUps(['plan:ts-0301-bb', 'plan:qu-0305-ee'], { kind: 'carry' })
    expect(carryCase.world.callsTo('task.apply')).toEqual([
      { board: 'b-alpha', apply: { op: 'move', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb' } },
      {
        board: 'b-alpha',
        apply: { op: 'link', id: RUN_TASK, version: 'v-main', args: { type: 'carries', to: 'ts-0301-bb' } },
      },
    ])
    expect(carryCase.loop.getState().followUps.find((each) => each.id === 'qu-0305-ee')).toMatchObject({
      where: 'private',
      status: 'open',
      category: 'ready',
    })

    // Direct carry on only a question performs no RPC mutation.
    const questionOnly = await openPlanReview([q])
    await questionOnly.loop.answerFollowUps(['plan:qu-0305-ee'], { kind: 'carry' })
    expect(questionOnly.world.callsTo('task.apply')).toEqual([])

    // Batch keep still applies to both tasks and questions.
    const keepCase = await openPlanReview([filed('ts-0301-bb', 'One'), q])
    await keepCase.loop.answerFollowUps(['plan:ts-0301-bb', 'plan:qu-0305-ee'], { kind: 'keep' })
    expect(keepCase.world.callsTo('task.apply')).toEqual([
      { board: 'b-alpha', apply: { op: 'move', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb' } },
      { board: 'b-alpha', apply: { op: 'move', id: 'plan:qu-0305-ee', version: 'v-qu-0305-ee' } },
    ])
  })

  test('foldFollowUp refuses folding a private task into another private task on a shared run task', async () => {
    const { world, loop } = await openPlanReview([
      filed('ts-0301-bb', 'Fold source'),
      filed('ts-0302-cc', 'Private target'),
    ])
    const applied = await loop.foldFollowUp('plan:ts-0301-bb', 'ts-0302-cc')
    expect(applied).toBe(false)
    expect(world.callsTo('task.apply')).toEqual([])
    expect(loop.getState().refusal).toContain('ts-0002-bb would link to ts-0302-cc, which is private')
    expect(loop.getState().followUps.find((each) => each.id === 'ts-0301-bb')).toMatchObject({
      where: 'private',
      status: 'ready',
      category: 'ready',
    })
  })

  test('foldFollowUp, dismissFollowUp, and answerFollowUps report true on success and false on refusal, conflict, or empty batch', async () => {
    const { world, loop } = await openPlanReview([
      filed('ts-0301-bb', 'First'),
      filed('ts-0302-cc', 'Second'),
    ])

    // Refused fold returns false.
    world.refuseFold = 'cannot fold right now'
    expect(await loop.foldFollowUp('plan:ts-0301-bb', OTHER_TASK)).toBe(false)
    expect(loop.getState().refusal).toBe('cannot fold right now')
    world.refuseFold = null

    // Version conflict on dismiss returns false.
    world.listing = world.listing.map((each) =>
      each.key === 'plan:ts-0301-bb' ? { ...each, version: 'v-stale-elsewhere' } : each,
    )
    expect(await loop.dismissFollowUp('plan:ts-0301-bb', 'not needed')).toBe(false)
    expect(loop.getState().refusal).toContain('changed since the page read it')

    // Partial batch failure applies the first item, fails on the second, and returns false.
    const partial = await openPlanReview([
      filed('ts-0301-bb', 'First'),
      filed('ts-0302-cc', 'Second'),
    ])
    let dismissCount = 0
    const origApply = partial.world.owner.rpc.bind(partial.world.owner)
    partial.world.owner.rpc = (async (method: string, params: unknown) => {
      if (method === 'task.apply' && (params as TaskApplyParamsInput).apply.op === 'setStatus') {
        dismissCount += 1
        if (dismissCount === 2) partial.world.refuseDismiss = 'second refused'
      }
      return origApply(method as never, params as never)
    }) as typeof partial.world.owner.rpc
    expect(
      await partial.loop.answerFollowUps(['plan:ts-0301-bb', 'plan:ts-0302-cc'], {
        kind: 'dismiss',
        reason: 'cleanup',
      }),
    ).toBe(false)
    expect(partial.loop.getState().refusal).toBe('second refused')
    expect(partial.loop.getState().followUps.find((each) => each.id === 'ts-0301-bb')).toMatchObject({
      status: 'dropped',
      category: 'dropped',
    })
    expect(partial.loop.getState().followUps.find((each) => each.id === 'ts-0302-cc')).toMatchObject({
      status: 'ready',
      category: 'ready',
    })

    // Retrying the failed item succeeds and returns true.
    partial.world.refuseDismiss = null
    expect(
      await partial.loop.dismissFollowUp('plan:ts-0302-cc', 'cleanup'),
    ).toBe(true)
    expect(partial.loop.getState().followUps.find((each) => each.id === 'ts-0302-cc')).toMatchObject({
      status: 'dropped',
      category: 'dropped',
      reason: 'cleanup',
    })

    // Empty / non-matching target list returns false.
    expect(await partial.loop.answerFollowUps(['plan:ts-9999-zz'], { kind: 'keep' })).toBe(false)
  })

  test('foldInPlan still allows folding a private task into another private task on a private run task', async () => {
    const world = new TaskFlowWorld()
    world.boards = [board('b-alpha', '/work/alpha')]
    world.sources = [PLAN]
    const privateRunTask = filed('ts-0002-bb', 'Private run work')
    const source = filed('ts-0301-bb', 'Fold source')
    const target = filed('ts-0302-cc', 'Private target')
    world.listing = [privateRunTask, source, target]
    const err = await foldInPlan(world.owner, 'b-alpha', privateTask('ts-0301-bb', 'Fold source'), 'ts-0302-cc', 'plan:ts-0002-bb')
    expect(err).toBeNull()
    expect(world.callsTo('task.apply')).toEqual([
      {
        board: 'b-alpha',
        apply: { op: 'fold', id: 'plan:ts-0301-bb', version: 'v-ts-0301-bb', args: { into: 'ts-0302-cc' } },
      },
      {
        board: 'b-alpha',
        apply: { op: 'link', id: 'plan:ts-0002-bb', version: 'v-ts-0002-bb', args: { type: 'carries', to: 'ts-0302-cc' } },
      },
    ])
  })

  test('resolveFollowUpQuestion resolves the question and puts recommended option first', async () => {
    const q = filed('qu-0305-ee', 'Which backend?', {
      kind: 'question',
      state: { status: 'open', category: 'ready' },
      path: 'private:epics/ep-006-wq-task-board/questions/qu-0305-ee.md',
      body: '## Question\n\nPick one.\n',
      fields: { run: 'r-1', root: 'private', options: ['Memory', 'File'], recommended: 'File' },
    })
    const { world, loop } = await openPlanReview([q])
    expect(loop.getState().followUps[0]?.options).toEqual(['File', 'Memory'])
    const err = await loop.resolveFollowUpQuestion('plan:qu-0305-ee', 'File')
    expect(err).toBeNull()
    expect(world.callsTo('task.apply')).toEqual([
      {
        board: 'b-alpha',
        apply: { op: 'resolve', id: 'plan:qu-0305-ee', version: 'v-qu-0305-ee', args: { choice: 'File' } },
      },
    ])
    expect(loop.getState().followUps[0]).toMatchObject({
      where: 'kept',
      category: 'done',
      decision: 'File',
    })
  })

  test('resolveFollowUpQuestion ignores branch-added questions and still resolves kept open questions', async () => {
    const branchQuestion = task('plan:qu-0306-ff', 'Branch question', 'open', 'ready', {
      checkout: '/tmp/work/r-1',
      kind: 'question',
      path: '.collide/planning/epics/ep-006-wq-task-board/questions/qu-0306-ff.md',
      body: '## Question\n\nAdded on branch.\n',
      fields: { options: ['A', 'B'], recommended: 'A' },
      version: 'v-branch-q',
    })
    const keptQuestion = task('plan:qu-0307-gg', 'Kept open question', 'open', 'ready', {
      kind: 'question',
      path: '.collide/planning/epics/ep-006-wq-task-board/questions/qu-0307-gg.md',
      body: '## Question\n\nAlready shared.\n',
      fields: { run: 'r-1', options: ['One', 'Two'], recommended: 'One' },
      version: 'v-kept-q',
    })
    const { world, loop } = await openPlanReview([branchQuestion, keptQuestion])
    world.diffs.set('r-1', diff([
      { path: '.collide/planning/epics/ep-006-wq-task-board/questions/qu-0306-ff.md', status: 'added', additions: 4, deletions: 0 },
    ]))
    await loop.open()
    await loop.idle()

    expect(loop.getState().followUps.find((each) => each.id === 'qu-0306-ff')?.where).toBe('branch')
    expect(await loop.resolveFollowUpQuestion('plan:qu-0306-ff', 'A')).toBeNull()
    expect(world.callsTo('task.apply')).toEqual([])

    expect(loop.getState().followUps.find((each) => each.id === 'qu-0307-gg')?.where).toBe('kept')
    expect(await loop.resolveFollowUpQuestion('plan:qu-0307-gg', 'One')).toBeNull()
    expect(world.callsTo('task.apply')).toEqual([
      {
        board: 'b-alpha',
        apply: { op: 'resolve', id: 'plan:qu-0307-gg', version: 'v-kept-q', args: { choice: 'One' } },
      },
    ])
  })
})

describe('Queue review follow-ups view', () => {
  const render = (followUps: readonly FollowUp[], foldedAfterStart: readonly { line: string; date: string; id: string; title: string }[] = []) =>
    renderToStaticMarkup(
      <Queue
        open={reviewItem('q-review', 'r-1', RUN_TASK)}
        others={[]}
        diff={diff()}
        diffProblem={null}
        followUps={followUps}
        followUpsProblem={null}
        foldedAfterStart={foldedAfterStart}
        askingAccept={false}
        picked={null}
        patch={null}
        sending={false}
        hostRefusal={null}
        sourceFacts={{}}
        confirmingDiscard={false}
        budget={parseBudget('')}
        record={null}
        actions={noopActions}
      />,
    )

  test('marks suggestions, shows batch checkboxes, and renders all four answers', () => {
    const html = render([
      privateTask('ts-0301-bb', 'Keep one', { suggest: 'keep' }),
      privateTask('ts-0302-cc', 'Fold one', { suggest: 'fold:ts-0009-zz' }),
    ])
    expect(html).toContain('Suggested: keep')
    expect(html).toContain('Suggested: fold into ts-0009-zz')
    expect(html).toContain('Select all')
    expect(html).toContain('Select follow-up ts-0301-bb')
    expect(html).toContain('Keep in the plan')
    expect(html).toContain('Fold into…')
    expect(html).toContain('Carry')
    expect(html).toContain('Dismiss')
  })

  test('renders lines folded into the task after start', () => {
    const line = '- (folded in 2026-12-31) ts-0400-aa: Late requirement'
    const html = render([], [{ line, date: '2026-12-31', id: 'ts-0400-aa', title: 'Late requirement' }])
    expect(html).toContain('Added after start')
    expect(html).toContain(line)
  })

  test('renders question options with recommended first and Re-prompt button once answered', () => {
    const openHtml = render([privateQuestion('qu-0305-ee', 'Which backend?')])
    expect(openHtml).toContain('Take recommendation')
    expect(openHtml).toContain('File (Recommended)')
    expect(openHtml).toContain('Memory')

    const answered = privateQuestion('qu-0305-ee', 'Which backend?', {
      where: 'kept',
      status: 'resolved',
      category: 'done',
      decision: 'File',
    })
    const answeredHtml = render([answered])
    expect(answeredHtml).toContain('Answered: File')
    expect(answeredHtml).toContain('Re-prompt with the answer')
    expect(formatQuestionReprompt(answered, 'File')).toBe(
      'Answer to question qu-0305-ee (Which backend?): File',
    )
  })

  test('does not render answer controls for open branch-added questions, but does for kept open questions', () => {
    const branchHtml = render([
      privateQuestion('qu-0306-ff', 'Branch question', { where: 'branch' }),
    ])
    expect(branchHtml).toContain('Comes with Accept')
    expect(branchHtml).not.toContain('Take recommendation')
    expect(branchHtml).not.toContain('Send answer')
    expect(branchHtml).not.toContain('Write your own answer')

    const keptHtml = render([
      privateQuestion('qu-0307-gg', 'Kept open question', { where: 'kept' }),
    ])
    expect(keptHtml).toContain('Take recommendation')
    expect(keptHtml).toContain('File (Recommended)')
    expect(keptHtml).toContain('Send answer')
  })
})

describe('Queue inline and batch follow-up forms preserve draft state on refusal', () => {
  type NodeProps = Record<string, unknown> & { children?: ReactNode }

  function textOf(node: ReactNode): string {
    if (node == null || typeof node === 'boolean') return ''
    if (typeof node === 'string' || typeof node === 'number') return String(node)
    if (Array.isArray(node)) return node.map(textOf).join('')
    if (isValidElement<NodeProps>(node)) return textOf(node.props.children)
    return ''
  }

  function renderTree(element: ReactNode, harness: Harness, path = 'root'): ReactNode {
    if (element == null || typeof element === 'boolean' || typeof element === 'string' || typeof element === 'number') {
      return element
    }
    if (Array.isArray(element)) {
      return element.map((child, idx) => renderTree(child, harness, `${path}[${idx}]`))
    }
    if (!isValidElement<NodeProps>(element)) return element
    const key = element.key != null ? `${path}:${String(element.key)}` : path
    if (element.type === Fragment) {
      return renderTree(element.props.children, harness, `${key}.frag`)
    }
    if (typeof element.type === 'function') {
      const fn = element.type as (props: NodeProps) => ReactNode
      const name = fn.name || 'anon'
      const compPath = `${key}.${name}`
      harness.currentPath = compPath
      harness.cursor = 0
      activeHarness = harness
      let rendered: ReactNode
      try {
        rendered = fn(element.props)
      } finally {
        activeHarness = null
      }
      return { ...element, props: { ...element.props, children: renderTree(rendered, harness, compPath) } }
    }
    if (element.props.children !== undefined) {
      return {
        ...element,
        props: { ...element.props, children: renderTree(element.props.children, harness, `${key}.${String(element.type)}`) },
      }
    }
    return element
  }

  function findAll(node: ReactNode, predicate: (el: ReactElement<NodeProps>) => boolean): ReactElement<NodeProps>[] {
    const found: ReactElement<NodeProps>[] = []
    const visit = (cur: ReactNode) => {
      if (cur == null || typeof cur === 'boolean' || typeof cur === 'string' || typeof cur === 'number') return
      if (Array.isArray(cur)) {
        cur.forEach(visit)
        return
      }
      if (!isValidElement<NodeProps>(cur)) return
      if (predicate(cur)) found.push(cur)
      visit(cur.props.children)
    }
    visit(node)
    return found
  }

  const findInput = (tree: ReactNode, ariaLabel: string) =>
    findAll(tree, (el) => el.type === 'input' && el.props['aria-label'] === ariaLabel)[0]

  const findButton = (tree: ReactNode, label: string) =>
    findAll(tree, (el) => el.type === 'button' && textOf(el.props.children).trim() === label)[0]

  const mountQueue = (followUps: readonly FollowUp[], actions: Partial<QueueActions>) => {
    const harness: Harness = { slots: new Map(), currentPath: '', cursor: 0 }
    const render = () =>
      renderTree(
        <Queue
          open={reviewItem('q-review', 'r-1', RUN_TASK)}
          others={[]}
          diff={diff()}
          diffProblem={null}
          followUps={followUps}
          followUpsProblem={null}
          askingAccept={false}
          picked={null}
          patch={null}
          sending={false}
          hostRefusal={null}
          sourceFacts={{}}
          confirmingDiscard={false}
          budget={parseBudget('')}
          record={null}
          actions={{ ...noopActions, ...actions }}
        />,
        harness,
      )
    return { render }
  }

  const flush = () => new Promise<void>((resolve) => setTimeout(resolve, 0))

  const changeInput = (input: ReactElement<NodeProps>, value: string) => {
    ;(input.props.onChange as (event: { target: { value: string } }) => void)({ target: { value } })
  }

  const submitForm = (form: ReactElement<NodeProps>) => {
    ;(form.props.onSubmit as (event: { preventDefault: () => void }) => void)({ preventDefault: () => {} })
  }

  const toggleCheckbox = (input: ReactElement<NodeProps>) => {
    ;(input.props.onChange as () => void)()
  }

  test('inline Fold keeps form open and preserves draft target on refusal, and closes on success', async () => {
    let nextResult = false
    const calls: Array<{ key: string; into: string }> = []
    const app = mountQueue([privateTask('ts-0301-bb', 'Fold me')], {
      foldFollowUp: async (key, into) => {
        calls.push({ key, into })
        return nextResult
      },
    })

    let tree = app.render()
    ;(findButton(tree, 'Fold into…')!.props.onClick as () => void)()
    tree = app.render()
    changeInput(findInput(tree, 'Fold ts-0301-bb into task')!, 'ts-0009-zz')
    tree = app.render()

    const form = findAll(tree, (el) => el.type === 'form')[0]!
    submitForm(form)
    await flush()
    tree = app.render()

    expect(calls).toEqual([{ key: 'plan:ts-0301-bb', into: 'ts-0009-zz' }])
    expect(findInput(tree, 'Fold ts-0301-bb into task')?.props.value).toBe('ts-0009-zz')

    nextResult = true
    submitForm(findAll(tree, (el) => el.type === 'form')[0]!)
    await flush()
    tree = app.render()

    expect(findInput(tree, 'Fold ts-0301-bb into task')).toBeUndefined()
  })

  test('inline Dismiss keeps form open and preserves draft reason on refusal, and clears/closes on success', async () => {
    let nextResult = false
    const calls: Array<{ key: string; reason: string | undefined }> = []
    const app = mountQueue([privateTask('ts-0301-bb', 'Dismiss me')], {
      dismissFollowUp: async (key, reason) => {
        calls.push({ key, reason })
        return nextResult
      },
    })

    let tree = app.render()
    ;(findButton(tree, 'Dismiss')!.props.onClick as () => void)()
    tree = app.render()
    changeInput(findInput(tree, 'Reason for dismissing ts-0301-bb')!, 'out of scope')
    tree = app.render()

    submitForm(findAll(tree, (el) => el.type === 'form')[0]!)
    await flush()
    tree = app.render()

    expect(calls).toEqual([{ key: 'plan:ts-0301-bb', reason: 'out of scope' }])
    expect(findInput(tree, 'Reason for dismissing ts-0301-bb')?.props.value).toBe('out of scope')

    nextResult = true
    submitForm(findAll(tree, (el) => el.type === 'form')[0]!)
    await flush()
    tree = app.render()

    expect(findInput(tree, 'Reason for dismissing ts-0301-bb')).toBeUndefined()
    // Reopening Dismiss confirms the draft reason was cleared on success.
    ;(findButton(tree, 'Dismiss')!.props.onClick as () => void)()
    tree = app.render()
    expect(findInput(tree, 'Reason for dismissing ts-0301-bb')?.props.value).toBe('')
  })

  test('batch Fold and Dismiss keep form open, draft input, and selection on refusal, and clear/close on success', async () => {
    let nextResult = false
    const app = mountQueue(
      [privateTask('ts-0301-bb', 'One'), privateTask('ts-0302-cc', 'Two')],
      {
        answerFollowUps: async () => nextResult,
      },
    )

    let tree = app.render()
    toggleCheckbox(findInput(tree, 'Select follow-up ts-0301-bb')!)
    toggleCheckbox(findInput(tree, 'Select follow-up ts-0302-cc')!)
    tree = app.render()

    // Batch Fold refusal preserves form, target, and selection.
    ;(findButton(tree, 'Fold selected…')!.props.onClick as () => void)()
    tree = app.render()
    changeInput(findInput(tree, 'Fold selected into task')!, 'ts-0009-zz')
    tree = app.render()
    submitForm(findAll(tree, (el) => el.type === 'form')[0]!)
    await flush()
    tree = app.render()

    expect(findInput(tree, 'Fold selected into task')?.props.value).toBe('ts-0009-zz')
    expect(findInput(tree, 'Select follow-up ts-0301-bb')?.props.checked).toBe(true)
    expect(findInput(tree, 'Select follow-up ts-0302-cc')?.props.checked).toBe(true)

    // Batch Fold success closes form, clears target, and clears selection.
    nextResult = true
    submitForm(findAll(tree, (el) => el.type === 'form')[0]!)
    await flush()
    tree = app.render()

    expect(findInput(tree, 'Fold selected into task')).toBeUndefined()
    expect(findInput(tree, 'Select follow-up ts-0301-bb')?.props.checked).toBe(false)
    expect(findInput(tree, 'Select follow-up ts-0302-cc')?.props.checked).toBe(false)

    // Reselect for batch Dismiss refusal and success checks.
    nextResult = false
    toggleCheckbox(findInput(tree, 'Select follow-up ts-0301-bb')!)
    toggleCheckbox(findInput(tree, 'Select follow-up ts-0302-cc')!)
    tree = app.render()

    // Reopening Fold confirms the draft target was cleared on success.
    ;(findButton(tree, 'Fold selected…')!.props.onClick as () => void)()
    tree = app.render()
    expect(findInput(tree, 'Fold selected into task')?.props.value).toBe('')

    // Batch Dismiss refusal preserves form, reason, and selection.
    ;(findButton(tree, 'Dismiss selected')!.props.onClick as () => void)()
    tree = app.render()
    changeInput(findInput(tree, 'Reason for dismissing selected')!, 'not now')
    tree = app.render()
    submitForm(findAll(tree, (el) => el.type === 'form')[0]!)
    await flush()
    tree = app.render()

    expect(findInput(tree, 'Reason for dismissing selected')?.props.value).toBe('not now')
    expect(findInput(tree, 'Select follow-up ts-0301-bb')?.props.checked).toBe(true)
    expect(findInput(tree, 'Select follow-up ts-0302-cc')?.props.checked).toBe(true)

    // Batch Dismiss success closes form, clears draft reason, and clears selection.
    nextResult = true
    submitForm(findAll(tree, (el) => el.type === 'form')[0]!)
    await flush()
    tree = app.render()

    expect(findInput(tree, 'Reason for dismissing selected')).toBeUndefined()
    expect(findInput(tree, 'Select follow-up ts-0301-bb')?.props.checked).toBe(false)
    expect(findInput(tree, 'Select follow-up ts-0302-cc')?.props.checked).toBe(false)

    // Reselecting and opening Fold/Dismiss confirms both batch drafts were cleared.
    toggleCheckbox(findInput(tree, 'Select follow-up ts-0301-bb')!)
    tree = app.render()
    ;(findButton(tree, 'Fold selected…')!.props.onClick as () => void)()
    tree = app.render()
    expect(findInput(tree, 'Fold selected into task')?.props.value).toBe('')
    ;(findButton(tree, 'Dismiss selected')!.props.onClick as () => void)()
    tree = app.render()
    expect(findInput(tree, 'Reason for dismissing selected')?.props.value).toBe('')
  })
})
