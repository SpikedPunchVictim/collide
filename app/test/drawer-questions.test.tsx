// View and reducer tests for showing a run's question first on its task (ts-0391-ep).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { createDrawerQuestionAnswerer, waitingQuestionsChanged } from '../src/drawer/Drawer.tsx'
import { DrawerView } from '../src/drawer/DrawerView.tsx'
import { partsOf } from '../src/drawer/model.ts'
import { createLoop } from '../src/loop/loop.ts'
import type { QueueItem, RunSummary } from '../src/loop/types.ts'
import { NeedsYouContext, isRunQuestionItem, needsYouTasks, waitingQuestionsForTask } from '../src/runs/questions.ts'
import { CardButton } from '../src/tasks/CardButton.tsx'
import { loadTasks } from '../src/tasks/load.ts'
import { cardOf } from '../src/tasks/model.ts'
import { World, board, permissionItem, run } from './support/loop-world.ts'
import { TODAY } from './support/today.ts'
import { flowWorld } from './support/worlds.ts'

const noop = () => {}

const askQuestion: QueueItem = {
  id: 'run-1-ask-unsure',
  kind: 'ask_human',
  run: 'run-1',
  task: 'plan:ts-9016-pp',
  phase: 'make-1',
  title: 'Which branch should the fix target?',
  since_ms: TODAY - 60_000,
  show: ['make/notes.md'],
  tokens: ['verify', 'stop_here'],
  answers: ['text', 'stop'],
  untrusted_input: false,
}

const permItem: QueueItem = permissionItem('perm-1', 'run-1', 'plan:ts-9016-pp')

const humanPhaseItem: QueueItem = {
  id: 'run-2-human-check-1',
  kind: 'human_phase',
  run: 'run-2',
  task: 'plan:ts-9014-nn',
  phase: 'check',
  title: 'Is it right?',
  since_ms: TODAY - 120_000,
  show: ['make/diff.md'],
  tokens: ['accept', 'reject'],
  answers: ['text', 'stop'],
  untrusted_input: false,
}

const liveRun: RunSummary = run('run-1', 'plan:ts-9016-pp', {
  board: 'b-alpha',
  state: { state: 'paused', cause: 'ask_human' },
})

const otherBoardRun: RunSummary = run('run-3', 'plan:ts-9099-zz', {
  board: 'b-beta',
  state: { state: 'paused', cause: 'ask_human' },
})

describe('question helpers', () => {
  test('only ask_human and human_phase run items count as run questions, never permissions', () => {
    expect(isRunQuestionItem(askQuestion)).toBe(true)
    expect(isRunQuestionItem(humanPhaseItem)).toBe(true)
    expect(isRunQuestionItem(permItem)).toBe(false)
    expect(isRunQuestionItem({ ...askQuestion, kind: 'review' })).toBe(false)
    expect(isRunQuestionItem({ ...askQuestion, run: undefined })).toBe(false)
  })

  test('needsYouTasks returns tasks on the current board with waiting run questions', () => {
    const otherBoardAsk: QueueItem = {
      ...askQuestion,
      id: 'run-3-ask-other',
      run: 'run-3',
      task: 'plan:ts-9099-zz',
    }
    const result = needsYouTasks('b-alpha', [liveRun, otherBoardRun], [askQuestion, permItem, otherBoardAsk])
    expect([...result]).toEqual(['plan:ts-9016-pp'])
  })

  test('needsYouTasks ignores permission prompts and reviews', () => {
    expect(needsYouTasks('b-alpha', [liveRun], [permItem]).size).toBe(0)
    expect(needsYouTasks('b-alpha', [liveRun], [{ ...askQuestion, kind: 'review' }]).size).toBe(0)
  })

  test('waitingQuestionsForTask matches by task or run, scopes to board, and excludes permissions', () => {
    const withoutTask: QueueItem = { ...askQuestion, id: 'run-1-ask-2', task: undefined, since_ms: TODAY - 10_000 }
    const sameKeyOtherBoardRun: RunSummary = run('run-other-board', 'plan:ts-9016-pp', {
      board: 'b-beta',
      state: { state: 'paused', cause: 'ask_human' },
    })
    const sameKeyOtherBoardAsk: QueueItem = {
      ...askQuestion,
      id: 'run-other-board-ask',
      run: 'run-other-board',
      since_ms: TODAY - 5_000,
    }
    const found = waitingQuestionsForTask(
      'b-alpha',
      'plan:ts-9016-pp',
      [liveRun, sameKeyOtherBoardRun],
      [withoutTask, permItem, askQuestion, sameKeyOtherBoardAsk],
    )
    expect(found.map((item) => item.id)).toEqual(['run-1-ask-unsure', 'run-1-ask-2'])
  })

  test('needsYouTasks and waitingQuestionsForTask fail closed when run is absent, run.board is missing, or board is null', () => {
    const missingRunAsk: QueueItem = {
      ...askQuestion,
      id: 'run-missing-ask',
      run: 'run-outside-window',
      task: 'plan:ts-9016-pp',
    }
    const missingRunHuman: QueueItem = {
      ...humanPhaseItem,
      id: 'run-missing-human',
      run: 'run-outside-window-2',
      task: 'plan:ts-9014-nn',
    }
    const boardlessRun: RunSummary = run('run-no-board', 'plan:ts-9016-pp', {
      board: undefined,
      state: { state: 'paused', cause: 'ask_human' },
    })
    const boardlessAsk: QueueItem = {
      ...askQuestion,
      id: 'run-no-board-ask',
      run: 'run-no-board',
      task: 'plan:ts-9016-pp',
    }
    const boardlessHuman: QueueItem = {
      ...humanPhaseItem,
      id: 'run-no-board-human',
      run: 'run-no-board',
      task: 'plan:ts-9014-nn',
    }
    const items = [missingRunAsk, missingRunHuman, boardlessAsk, boardlessHuman]

    expect([...needsYouTasks('b-alpha', [boardlessRun], items)]).toEqual([])
    expect(waitingQuestionsForTask('b-alpha', 'plan:ts-9016-pp', [boardlessRun], items)).toEqual([])
    expect(waitingQuestionsForTask('b-alpha', 'plan:ts-9014-nn', [boardlessRun], items)).toEqual([])

    expect([...needsYouTasks(null, [liveRun], [askQuestion, humanPhaseItem])]).toEqual([])
    expect(waitingQuestionsForTask(null, 'plan:ts-9016-pp', [liveRun], [askQuestion])).toEqual([])
  })

  test('waitingQuestionsChanged refreshes only when the same board and task changes', () => {
    const prev = { boardId: 'b-alpha', key: 'plan:ts-9016-pp', sig: 'run-1-ask-unsure' }
    expect(waitingQuestionsChanged(null, 'b-alpha', 'plan:ts-9016-pp', 'run-1-ask-unsure')).toBe(false)
    expect(waitingQuestionsChanged(prev, 'b-alpha', 'plan:ts-9016-pp', 'run-1-ask-unsure')).toBe(false)
    expect(waitingQuestionsChanged(prev, 'b-alpha', 'plan:ts-9016-pp', '')).toBe(true)
    expect(waitingQuestionsChanged(prev, 'b-alpha', 'plan:ts-9014-nn', '')).toBe(false)
    expect(waitingQuestionsChanged(prev, 'b-beta', 'plan:ts-9016-pp', '')).toBe(false)
  })

  test('createDrawerQuestionAnswerer refreshes task.get even after a refused concurrent answer', async () => {
    let refreshes = 0
    const answerer = createDrawerQuestionAnswerer(
      async () => 'item "run-1-ask-unsure" was answered already',
      () => {
        refreshes += 1
      },
    )
    const refused = await answerer(askQuestion, { type: 'text', text: 'verify' })
    expect(refused).toBe('item "run-1-ask-unsure" was answered already')
    expect(refreshes).toBe(1)
  })
})

describe('CardButton Needs you badge', () => {
  test('shows Needs you when the task has a waiting question', async () => {
    const world = flowWorld()
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const task = data.tasks.find((each) => each.key === 'plan:ts-9016-pp')!
    const card = cardOf(task, data, 'status')

    const withQuestion = renderToString(
      <NeedsYouContext.Provider value={new Set([card.key])}>
        <CardButton card={card} selected={false} flash={false} onSelect={noop} />
      </NeedsYouContext.Provider>,
    )
    expect(withQuestion).toContain('Needs you')
    expect(withQuestion).toContain('data-needs-you="true"')

    const withoutQuestion = renderToString(
      <NeedsYouContext.Provider value={new Set()}>
        <CardButton card={card} selected={false} flash={false} onSelect={noop} />
      </NeedsYouContext.Provider>,
    )
    expect(withoutQuestion).not.toContain('data-needs-you-badge="true"')
    expect(withoutQuestion).not.toContain('Needs you')
  })
})

describe('DrawerView waiting question and Questions and answers', () => {
  test('puts the waiting question first, with offered tokens and an answer box', async () => {
    const world = flowWorld()
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const shown = data.tasks.find((each) => each.key === 'plan:ts-9016-pp')!
    const got = await world.owner.rpc('task.get', { board: 'b-alpha', id: 'plan:ts-9016-pp' })

    const html = renderToString(
      <DrawerView
        now={TODAY}
        shown={shown}
        got={got}
        problem={null}
        data={data}
        board={{ name: 'alpha', line: 'main' }}
        shut={[]}
        changes={null}
        waitingQuestions={[askQuestion]}
        onAnswerQuestion={async () => null}
        onFlip={noop}
        onOpenTask={noop}
        onOpenFile={noop}
        onClose={noop}
      />,
    )

    const waitingAt = html.indexOf('data-waiting-questions')
    const firstPartAt = html.indexOf('data-part=')
    expect(waitingAt).toBeGreaterThan(-1)
    expect(firstPartAt).toBeGreaterThan(waitingAt)
    expect(html).toContain('Needs you')
    expect(html).toContain('Which branch should the fix target?')
    expect(html).toContain('make/notes.md')
    expect(html).toContain('>verify<')
    expect(html).toContain('>stop_here<')
    expect(html).toContain('Stop run')
    expect(html).toContain('aria-label="Answer the question"')
    expect(html).toContain('Send answer')
  })

  test('renders a raise_cap control for budget ask_human items', async () => {
    const world = flowWorld()
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const shown = data.tasks.find((each) => each.key === 'plan:ts-9016-pp')!
    const got = await world.owner.rpc('task.get', { board: 'b-alpha', id: 'plan:ts-9016-pp' })
    const budgetItem: QueueItem = {
      id: 'run-1-ask-budget',
      kind: 'ask_human',
      run: 'run-1',
      task: 'plan:ts-9016-pp',
      phase: 'make-1',
      title: 'The run used $1.00 of its $1.00 budget; raise the cap to go on or stop.',
      since_ms: TODAY - 30_000,
      show: [],
      tokens: [],
      answers: ['raise_cap', 'stop'],
      untrusted_input: false,
    }

    const html = renderToString(
      <DrawerView
        now={TODAY}
        shown={shown}
        got={got}
        problem={null}
        data={data}
        board={{ name: 'alpha', line: 'main' }}
        shut={[]}
        changes={null}
        waitingQuestions={[budgetItem]}
        onAnswerQuestion={async () => null}
        onFlip={noop}
        onOpenTask={noop}
        onOpenFile={noop}
        onClose={noop}
      />,
    )

    expect(html).toContain('raise the cap to go on or stop')
    expect(html).toContain('aria-label="Raise budget cap (USD)"')
    expect(html).toContain('Raise the limit')
    expect(html).toContain('Stop run')
  })

  test('lists Questions and answers with run, phase, time, answer and who answered', async () => {
    const world = flowWorld()
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const shown = data.tasks.find((each) => each.key === 'plan:ts-9014-nn')!
    const baseGot = await world.owner.rpc('task.get', { board: 'b-alpha', id: 'plan:ts-9014-nn' })
    const got = {
      ...baseGot,
      questions: [
        {
          id: 'run-2-human-check-2',
          kind: 'human_phase' as const,
          task: 'plan:ts-9014-nn',
          run: 'run-2',
          phase: 'check',
          round: 2,
          asked_ms: TODAY - 120_000,
          text: 'Ship the patch?',
          tokens: ['accept', 'reject'],
          answer: 'accept',
          answered_by: 'person',
          answered_ms: TODAY - 60_000,
        },
        {
          id: 'run-1-ask-unsure',
          kind: 'ask_human' as const,
          task: 'plan:ts-9014-nn',
          run: 'run-1',
          phase: 'make-1',
          asked_ms: TODAY - 300_000,
          text: 'Wait for review?',
          tokens: [],
        },
      ],
    }

    expect(partsOf({ shown, got, data, board: null, now: TODAY }).find((p) => p.id === 'questions')).toEqual({
      id: 'questions',
      title: 'Questions and answers',
      note: '1 open',
    })

    const html = renderToString(
      <DrawerView
        now={TODAY}
        shown={shown}
        got={got}
        problem={null}
        data={data}
        board={{ name: 'alpha', line: 'main' }}
        shut={[]}
        changes={null}
        waitingQuestions={[]}
        onFlip={noop}
        onOpenTask={noop}
        onOpenFile={noop}
        onClose={noop}
      />,
    )

    expect(html).toContain('Questions and answers')
    expect(html).toContain('run-2')
    expect(html).toContain('check (round 2)')
    expect(html).toContain('Ship the patch?')
    expect(html).toContain('accept')
    expect(html).toContain('by person')
    expect(html).toContain('run-1')
    expect(html).toContain('make-1')
    expect(html).toContain('Wait for review?')
    expect(html).toContain('Unanswered')
  })
})

describe('loop answerText for drawer questions', () => {
  test('resumes the run, clears the Queue item, and refuses a concurrent second answer', async () => {
    const world = new World()
    world.boards = [board('b-alpha', '/repo')]
    world.runs.set(liveRun.id, liveRun)
    world.items = [askQuestion]
    let release!: () => void
    const gate = new Promise<void>((resolve) => {
      release = resolve
    })
    const calls: string[] = []
    world.owner.handle('queue.answer', async (params) => {
      calls.push(`${params.item}:${params.answer.type === 'text' ? params.answer.text : params.answer.type}`)
      await gate
      const found = world.items.find((each) => each.id === params.item)
      if (!found) return { outcome: 'refused', message: `item "${params.item}" was answered already` }
      world.items = world.items.filter((each) => each.id !== params.item)
      const current = world.runs.get('run-1')
      if (current !== undefined) world.runs.set('run-1', { ...current, state: { state: 'running' } })
      return { outcome: 'done' }
    })

    const loop = createLoop(world.owner)
    await loop.open()
    expect(loop.getState().items.map((item) => item.id)).toEqual(['run-1-ask-unsure'])

    const first = loop.answerText('run-1-ask-unsure', 'verify')
    const second = await loop.answerText('run-1-ask-unsure', 'stop_here')
    expect(second).toBe('Another answer is being sent.')

    release()
    expect(await first).toBeNull()
    expect(calls).toEqual(['run-1-ask-unsure:verify'])
    expect(loop.getState().items).toEqual([])
    expect(loop.getState().runs[0]?.state).toEqual({ state: 'running' })
    loop.close()
  })

  test('returns the daemon refusal message when another answer already won', async () => {
    const world = new World()
    world.boards = [board('b-alpha', '/repo')]
    world.runs.set(liveRun.id, liveRun)
    world.items = [askQuestion]
    world.owner.handle('queue.answer', async (params) => {
      world.items = []
      return { outcome: 'refused', message: `item "${params.item}" was answered already` }
    })

    const loop = createLoop(world.owner)
    await loop.open()
    const error = await loop.answerText('run-1-ask-unsure', 'verify')
    expect(error).toBe('item "run-1-ask-unsure" was answered already')
    loop.close()
  })

  test('raiseCap sends a USD raise_cap answer, clears the Queue item, and resumes the run', async () => {
    const budgetItem: QueueItem = {
      id: 'run-1-ask-budget',
      kind: 'ask_human',
      run: 'run-1',
      task: 'plan:ts-9016-pp',
      phase: 'make-1',
      title: 'The run used $1.00 of its $1.00 budget; raise the cap to go on or stop.',
      since_ms: TODAY - 30_000,
      show: [],
      tokens: [],
      answers: ['raise_cap', 'stop'],
      untrusted_input: false,
    }
    const world = new World()
    world.boards = [board('b-alpha', '/repo')]
    world.runs.set(liveRun.id, liveRun)
    world.items = [budgetItem]
    const sent: unknown[] = []
    world.owner.handle('queue.answer', async (params) => {
      sent.push(params)
      world.items = []
      const current = world.runs.get('run-1')
      if (current !== undefined) world.runs.set('run-1', { ...current, state: { state: 'running' } })
      return { outcome: 'done' }
    })

    const loop = createLoop(world.owner)
    await loop.open()
    await loop.raiseCap('run-1-ask-budget', 10)
    expect(sent).toEqual([
      {
        item: 'run-1-ask-budget',
        answer: { type: 'raise_cap', amount: { amount: 10, currency: 'USD' } },
      },
    ])
    expect(loop.getState().items).toEqual([])
    expect(loop.getState().runs[0]?.state).toEqual({ state: 'running' })
    loop.close()
  })
})
