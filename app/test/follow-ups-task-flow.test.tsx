// Follow-ups Task flow (ts-0390-zc; 0.10, Task flow): reducer tests per answer (Keep, Fold into…, Carry, Dismiss,
// Resolve), loop controller tests verifying exact RPC payloads, folded-after-start diffing, and view render tests for
// suggestions, batch checkboxes, question options, and Re-prompt with the answer.
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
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
  foldFollowUp: none,
  carryFollowUp: none,
  dismissFollowUp: none,
  answerFollowUps: none,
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
    await loop.foldFollowUp('plan:ts-0301-bb', 'ts-0302-cc')
    expect(world.callsTo('task.apply')).toEqual([])
    expect(loop.getState().refusal).toContain('ts-0002-bb would link to ts-0302-cc, which is private')
    expect(loop.getState().followUps.find((each) => each.id === 'ts-0301-bb')).toMatchObject({
      where: 'private',
      status: 'ready',
      category: 'ready',
    })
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
})
