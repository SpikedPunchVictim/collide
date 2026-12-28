import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { loadTasks } from '../src/tasks/load.ts'
import { PlanningView, type PlanningViewProps } from '../src/planning/PlanningView.tsx'
import { askForTasks, leftToDo } from '../src/planning/model.ts'
import type { TasksData, Task } from '../src/tasks/types.ts'
import { planningWorld } from './support/planning-world.ts'

// The Planning tab drawn to text over the scripted world (ts-0544-pc). What a click does is in
// `browser/fake-planning.spec.ts`, and the counts against the real CLI are in `browser/planning.spec.ts`.

const noop = () => {}

async function page(over: Partial<PlanningViewProps> = {}, change: (data: TasksData) => TasksData = (d) => d) {
  const world = planningWorld()
  const data = change(await loadTasks(world.owner, 'b-alpha', null))
  const sections = await world.owner.rpc('task.sections', { board: 'b-alpha' })
  return renderToString(
    <PlanningView
      data={data}
      sections={sections}
      shown="new"
      onShow={noop}
      drafts={{ values: {}, set: noop }}
      onOpenTask={noop}
      onStart={noop}
      apply={async () => null}
      {...over}
    />,
  )
}

const words = (html: string) => html.replace(/<!-- -->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ')
const acceptButton = (html: string) => html.match(/<button[^>]*>Accept the plan<\/button>/)?.[0] ?? ''

/** The plan with a question it includes, open or answered. */
const withQuestion =
  (category: 'ready' | 'done') =>
  (data: TasksData): TasksData => {
    const plan = data.corpus.find((task) => task.key === 'plan:pr-0001-aa') as Task
    const question: Task = {
      ...plan,
      key: 'plan:qu-0009-zz',
      id: 'qu-0009-zz',
      kind: 'question',
      title: 'Keep the old API?',
      state: { status: category === 'done' ? 'resolved' : 'open', category },
      links: [],
      fields: { options: ['Keep it', 'Drop it'], recommended: 'Drop it' },
    }
    const linked = { ...plan, links: [...plan.links, { type: 'includes', to: 'qu-0009-zz' }] }
    return { ...data, corpus: [...data.corpus.map((task) => (task === plan ? linked : task)), question] }
  }

describe('a new plan', () => {
  test('asks what to build, with the agent, and lists the plans', async () => {
    const said = words(await page())
    expect(said).toContain('What do you want to build?')
    expect(said).toContain('Claude Code')
    expect(said).toContain('Board UI before GitHub')
    expect(said).toContain('GitHub source')
    expect(said).toContain('nothing to answer')
    expect(said).toContain('with no task')
    expect(said).not.toMatch(/Stage\s+\d|1 of 5 done/)
  })

  test('keeps the words typed', async () => {
    expect(await page({ drafts: { values: { new: 'A night mode' }, set: noop } })).toContain('>A night mode</textarea>')
  })
})

describe('an open plan', () => {
  test('shows its parts under its own sections, with the task that builds each', async () => {
    const said = words(await page({ shown: 'plan:pr-0001-aa', onAskTasks: noop }))
    expect(said).toContain('Columns from each source')
    expect(said).toContain('Field')
    expect(said).toContain('Add a part')
    expect(said).toContain('Ask for the missing tasks')
  })

  test('turns Accept off while a question is open, and says what is left', async () => {
    const html = await page({ shown: 'plan:pr-0001-aa' }, withQuestion('ready'))
    expect(acceptButton(html)).toContain('disabled=""')
    expect(words(html)).toContain('Answer 1 question first.')
    expect(words(html)).toContain('1 to answer')
    expect(words(html)).toContain('Drop it recommended')
  })

  test('lets the plan be accepted once its questions are answered', async () => {
    const html = await page({ shown: 'plan:pr-0001-aa' }, withQuestion('done'))
    expect(acceptButton(html)).not.toContain('disabled=""')
  })

  test('keeps an edit that is half typed', async () => {
    const drafts = { values: { 'plan:pr-0001-aa/F1/title': 'Half a ti' }, set: noop }
    expect(await page({ shown: 'plan:pr-0001-aa', drafts })).toContain('value="Half a ti"')
  })

  test('has nothing to accept without parts', () => {
    expect(leftToDo(0, 0)).toBe('It has no parts yet.')
    expect(askForTasks('pr-0001-aa', ['F2', 'F3'])).toContain('(F2, F3)')
  })
})

describe('what we are building', () => {
  test('lists every part with its task, and warns of a near-duplicate section', async () => {
    const said = words(await page({ shown: 'all' }))
    expect(said).toContain('Show only parts with no task')
    expect(said).toContain('looks like Settings')
    expect(said).toContain('no task yet')
  })
})
