import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { PlanDoc } from '../src/planning/PlanDoc.tsx'
import { featureRowsOf, readinessOf } from '../src/planning/model.ts'
import { loadTasks } from '../src/tasks/load.ts'
import type { TasksData, Task } from '../src/tasks/types.ts'
import { planningWorld } from './support/planning-world.ts'

// The Readiness checklist and the Quality tab over a ready, a half-ready and an empty proposal (ts-0437-ay).

const PLAN = 'plan:pr-0009-rr'

/** The scripted world with one more proposal, `pr-0009-rr`, and the items it names. */
async function over(plan: Partial<Task>, others: readonly Partial<Task>[] = []) {
  const read = await loadTasks(planningWorld().owner, 'b-alpha', null)
  const like = read.corpus.find((each) => each.key === 'plan:pr-0001-aa') as Task
  const item = (fields: Partial<Task>): Task => ({
    ...like,
    links: [],
    features: undefined,
    featureProblems: undefined,
    coverage: undefined,
    decisions: undefined,
    assumptions: undefined,
    findings: undefined,
    partProblems: undefined,
    ...fields,
  })
  const added = [
    item({ key: PLAN, id: 'pr-0009-rr', kind: 'proposal', title: 'The plan', ...plan }),
    ...others.map(item),
  ]
  const data: TasksData = { ...read, corpus: [...read.corpus, ...added] }
  return { data, plan: added[0]! }
}

const spike = (category: 'active' | 'done'): Partial<Task> => ({
  key: 'plan:sp-0008-zz',
  id: 'sp-0008-zz',
  kind: 'spike',
  title: 'Is it fast',
  state: { status: category === 'done' ? 'concluded' : 'running', category },
  links: [{ type: 'informs', to: 'pr-0009-rr' }],
})

const question = (category: 'ready' | 'done'): Partial<Task> => ({
  key: 'plan:qu-0001-aa',
  id: 'qu-0001-aa',
  kind: 'question',
  title: 'Which store',
  state: { status: category === 'done' ? 'resolved' : 'open', category },
})

const build: Partial<Task> = {
  key: 'plan:ts-0009-aa',
  id: 'ts-0009-aa',
  kind: 'task',
  title: 'Build it',
  links: [{ type: 'implements', to: 'pr-0009-rr#F1' }],
}

const parts = (sound: boolean): Partial<Task> => ({
  links: [{ type: 'includes', to: 'qu-0001-aa' }],
  features: [{ id: 'F1', section: sound ? 'Board' : '', title: 'Columns', summary: 'Show them' }],
  coverage: { featuresWithoutTask: sound ? [] : ['F1'], tasksWithoutFeature: sound ? [] : ['ts-0001-aa'] },
  decisions: [
    {
      id: 'D1',
      title: 'Keep files',
      text: 'Files stay.',
      passedOn: sound ? ['a database: a second truth'] : [],
      evidence: [
        { target: 'sp-0008-zz', kind: 'item', status: sound ? 'concluded' : 'running' },
        { target: 'pr-0009-rr#F1', kind: 'feature', proposal: 'pr-0009-rr' },
        { target: 'docs/a.md', kind: 'path' },
      ],
      line: 3,
    },
  ],
  assumptions: [
    {
      id: 'A1',
      title: 'Fast enough',
      text: 'A scan is quick.',
      state: sound ? 'accepted risk' : 'unverified',
      evidence: [],
      spike: 'sp-0008-zz',
      spikeStatus: sound ? 'concluded' : 'running',
      line: 9,
    },
  ],
  findings: [
    { id: 'R1', section: 'Red-team', severity: 'high', title: 'No owner', text: '', open: !sound, line: 14 },
  ],
})

const ready = () => over(parts(true), [spike('done'), question('done'), build])
const half = () => over(parts(false), [spike('active'), question('ready')])
const empty = () => over({ state: { status: 'draft', category: 'ready' } })

const marks = async (world: ReturnType<typeof over>) => {
  const { data, plan } = await world
  return Object.fromEntries(readinessOf(plan, data).map((line) => [line.id, line.ok || line.why]))
}

describe('the readiness lines', () => {
  test('are all right over a ready proposal', async () => {
    expect(await marks(ready())).toEqual({
      features: true,
      unsorted: true,
      spikes: true,
      questions: true,
      coverage: true,
      assumptions: true,
      redteam: true,
      decisions: true,
    })
  })

  test('say what is left over a half-ready one', async () => {
    expect(await marks(half())).toEqual({
      features: true,
      unsorted: 'F1',
      spikes: 'sp-0008-zz is running',
      questions: 'qu-0001-aa is open',
      coverage: 'F1 has no task; ts-0001-aa has no feature',
      assumptions: 'A1 is unverified',
      redteam: 'R1 is open and high',
      decisions: 'D1 names none',
    })
  })

  test('over an empty one, only the red-team pass is missing', async () => {
    expect(await marks(empty())).toEqual({
      features: true,
      unsorted: true,
      spikes: true,
      questions: true,
      coverage: true,
      assumptions: true,
      redteam: 'no pass has reported',
      decisions: true,
    })
  })

  test('are advice, but for the two moves Collide refuses', async () => {
    const { data, plan } = await half()
    const gated = readinessOf(plan, data).flatMap((line) => (line.gate ? [[line.id, line.gate]] : []))
    expect(gated).toEqual([
      ['features', 'proposed'],
      ['questions', 'accepted'],
    ])
  })
})

describe('the panel', () => {
  const panel = async (world: ReturnType<typeof over>, tab: 'plan' | 'quality') => {
    const { data, plan } = await world
    const features = featureRowsOf(data, null).filter((row) => row.proposalKey === PLAN)
    const html = renderToString(
      <PlanDoc
        plan={plan}
        features={features}
        data={data}
        drafts={{ values: {}, set: () => {} }}
        onOpenTask={() => {}}
        tab={tab}
      />,
    ).replace(/<!-- -->/g, '')
    return { html, said: html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ') }
  }

  test('counts the readiness lines on the Plan tab', async () => {
    expect((await panel(ready(), 'plan')).said).toContain('Readiness: 8 of 8')
    expect((await panel(half(), 'plan')).said).toContain('Readiness: 1 of 8')
    expect((await panel(empty(), 'plan')).said).toContain('Readiness: 7 of 8')
  })

  test('maps coverage, and links the decisions and assumptions to their items', async () => {
    const { html, said } = await panel(ready(), 'quality')
    expect(said).toContain('F1 Columns 0009-aa')
    expect(said).toContain('Passed on: a database: a second truth')
    expect(said).toContain('Evidence:')
    // An item opens it, a feature opens its proposal, and a path is words.
    expect(html).toContain('title="Is it fast">sp-0008-zz</button>')
    expect(html).toContain('title="The plan">pr-0009-rr#F1</button>')
    expect(html).toContain('<span>docs/a.md')
    expect(said).toContain('Spike: sp-0008-zz (concluded)')
  })

  test('shows what a half-ready proposal lacks', async () => {
    const { said } = await panel(half(), 'quality')
    expect(said).toContain('F1 Columns no task')
    expect(said).toContain('no feature')
    expect(said).toContain('A1 Fast enough unverified')
  })

  test('lists only tasks under a feature', async () => {
    const spiked = { ...spike('active'), links: [{ type: 'implements', to: 'pr-0009-rr#F1' }] }
    const { said } = await panel(over(parts(false), [spiked]), 'quality')
    expect(said).toContain('F1 Columns no task')
  })

  test('says an empty proposal has nothing yet', async () => {
    const { said } = await panel(empty(), 'quality')
    expect(said).toContain('No parts yet.')
    expect(said).toContain('No decisions yet.')
    expect(said).toContain('No assumptions yet.')
  })
})
