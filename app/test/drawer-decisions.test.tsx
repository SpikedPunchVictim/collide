import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { TASK_BODIES_MAX, decisionText, decisionsOf } from '../src/drawer/decisions.ts'
import { DrawerView } from '../src/drawer/DrawerView.tsx'
import { readDecisionBodies } from '../src/drawer/load.ts'
import { type DrawerInput, partsOf } from '../src/drawer/model.ts'
import { loadTasks } from '../src/tasks/load.ts'
import type { TasksWorld } from './support/tasks-world.ts'
import { decisionBody, flowWorld, question } from './support/worlds.ts'
import { TODAY } from './support/today.ts'

// What the drawer lists as a task's decisions (ts-0282-ba; note 91 of the board mock), over the questions of the
// `tasks-flow` world, read over the wire the daemon gives. The part is read only: it writes nothing.

const noop = () => {}

async function inputOf(world: TasksWorld, key: string): Promise<DrawerInput> {
  const data = await loadTasks(world.owner, 'b-alpha', null)
  const shown = data.tasks.find((each) => each.key === `plan:${key}`)!
  const got = await world.owner.rpc('task.get', { board: 'b-alpha', id: `plan:${key}` })
  return { shown, got, data, board: null, now: TODAY }
}

/** The drawer as the page draws it: the answers are read as the page reads them, with `task.bodies`. */
async function drawer(key: string, world: TasksWorld = flowWorld(), onShowQueue: (() => void) | null = noop) {
  const input = await inputOf(world, key)
  const wanted = decisionsOf(input.got, input.data, null, TODAY).bodyKeys
  const bodies = wanted.length === 0 ? null : await readDecisionBodies(world.owner, 'b-alpha', wanted)
  return renderToString(
    <DrawerView
      now={TODAY}
      shown={input.shown}
      got={input.got}
      problem={null}
      data={input.data}
      board={{ name: 'alpha', line: 'main' }}
      shut={[]}
      changes={null}
      bodies={bodies}
      onShowQueue={onShowQueue ?? undefined}
      onFlip={noop}
      onOpenTask={noop}
      onOpenFile={noop}
      onClose={noop}
    />,
  )
}

const words = (html: string) =>
  html
    .replace(/<[^>]+>/g, ' ')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .replace(/\s+/g, ' ')
    .trim()
const partIds = (html: string) => [...html.matchAll(/data-part="([^"]+)"/g)].map((each) => each[1]!)

/** The part's own html. */
function partOf(html: string, id: string): string {
  const from = html.indexOf(`data-part="${id}"`)
  if (from < 0) return ''
  const next = html.indexOf('<section', from)
  return html.slice(from, next < 0 ? undefined : next)
}

/** Each decision of the part, by the question's id, as the html it is drawn in. */
function rowsOf(html: string): Map<string, string> {
  const found = [...partOf(html, 'decisions').matchAll(/<li data-decision="([^"]+)"[^>]*>(.*?)<\/li>/g)]
  return new Map(found.map((each) => [each[1]!, each[2]!]))
}

const ROW_IDS = ['qu-0013-ff', 'qu-0012-aa', 'qu-0011-bb', 'qu-0010-cc', 'qu-0009-dd', 'qu-0008-ee', 'qu-0007-gg']

describe('the Decisions part', () => {
  test('is drawn for a task with a question linked to it, first, before the waits and the changes', async () => {
    const parts = ['decisions', 'waits', 'unblocks', 'changes', 'copies', 'details']
    expect(partIds(await drawer('ts-9016-pp'))).toEqual(parts)
  })

  test('is not drawn for a task with no question linked to it', async () => {
    expect(partIds(await drawer('ts-9014-nn'))).not.toContain('decisions')
  })

  test('says on its bar how many questions are open', async () => {
    const input = await inputOf(flowWorld(), 'ts-9016-pp')
    expect(partsOf(input).find((part) => part.id === 'decisions')).toEqual({
      id: 'decisions',
      title: 'Decisions',
      note: '1 open',
    })
  })

  test('says nothing of open ones on its bar when every question is answered', async () => {
    const world = flowWorld()
    world.listing = world.listing.filter((each) => each.key !== 'plan:qu-0012-aa')
    const input = await inputOf(world, 'ts-9016-pp')
    expect(partsOf(input).find((part) => part.id === 'decisions')?.note ?? null).toBeNull()
  })

  test('lists the questions newest first, by the number of the id', async () => {
    expect([...rowsOf(await drawer('ts-9016-pp')).keys()]).toEqual(ROW_IDS)
  })

  test('leaves the questions out of the Links part, which the decisions show', async () => {
    expect(partIds(await drawer('ts-9016-pp'))).not.toContain('links')
  })

  test('keeps an incoming link from something that is not a question in the Links part', async () => {
    const world = flowWorld()
    world.listing = [
      ...world.listing,
      {
        ...question('sp-0001-aa', 'A spike', 'open', { links: [{ type: 'informs', to: 'ts-9014-nn' }] }),
        kind: 'spike',
      },
    ]
    const html = await drawer('ts-9014-nn', world)
    expect(partIds(html)).toEqual(['waits', 'unblocks', 'links', 'changes', 'copies', 'details'])
  })
})

describe('an open decision', () => {
  test('says how it is linked, and has no date', async () => {
    const row = words(rowsOf(await drawer('ts-9016-pp')).get('qu-0012-aa')!)
    expect(row).toContain('qu-0012-aa')
    expect(row).toContain('raised by run r-5')
    expect(row).toContain('open')
    expect(row).not.toMatch(/\d{4}-\d{2}-\d{2}/)
  })

  test('lists its options as chips, the recommended one first and in words', async () => {
    const row = rowsOf(await drawer('ts-9016-pp')).get('qu-0012-aa')!
    const chips = [...row.matchAll(/<span data-option[^>]*>(.*?)<\/span>/g)].map((each) => words(each[1]!))
    expect(chips).toEqual(['Everywhere (Recommended)', 'Only there', 'Nowhere'])
  })

  test('has a button that shows the Queue, and no other control', async () => {
    const row = rowsOf(await drawer('ts-9016-pp')).get('qu-0012-aa')!
    // The id of the question is a button too, which opens the task: it is not a control of the decision.
    const buttons = [...row.matchAll(/<button(?![^>]*data-open)[^>]*>(.*?)<\/button>/g)].map((each) => words(each[1]!))
    expect(buttons).toEqual(['Answer on the Overview'])
    expect(row).not.toMatch(/<(input|textarea|select|form)/)
  })

  test('has no button when the page gave none to show the Queue by', async () => {
    const row = rowsOf(await drawer('ts-9016-pp', flowWorld(), null)).get('qu-0012-aa')!
    expect(row).not.toContain('Answer on the Overview')
  })
})

describe('an answered decision', () => {
  test('says "Chose" and the option, with its day, and is linked by informs', async () => {
    const row = words(rowsOf(await drawer('ts-9016-pp')).get('qu-0011-bb')!)
    expect(row).toContain('informs this task')
    expect(row).toContain('Saturday')
    expect(row).toContain('Chose Keep the old logo')
    expect(row).not.toContain('(Recommended)')
  })

  test('says Yesterday for a decision of the day before, and the weekday and day for older ones', async () => {
    const world = flowWorld()
    const dated = (id: string, day: string) =>
      question(id, `Question ${id}`, 'resolved', {
        fields: { options: ['Yes', 'No'], recommended: 'Yes', resolved_by: `human:${day}` },
        links: [{ type: 'informs', to: 'ts-9014-nn' }],
      })
    world.listing = [...world.listing, dated('qu-0201-zz', '2026-12-07'), dated('qu-0202-zz', '2026-12-03')]
    const rows = rowsOf(await drawer('ts-9014-nn', world))
    expect(words(rows.get('qu-0201-zz')!)).toContain('· Yesterday')
    expect(words(rows.get('qu-0202-zz')!)).toContain('· Thursday')
  })

  test('says "(Recommended)" when the option chosen was the recommended one', async () => {
    const row = words(rowsOf(await drawer('ts-9016-pp')).get('qu-0009-dd')!)
    expect(row).toContain('Chose Use the new logo (Recommended)')
  })

  test('says "In your words" for a text that is no option, and draws it as text', async () => {
    const html = await drawer('ts-9016-pp')
    const row = rowsOf(html).get('qu-0010-cc')!
    expect(words(row)).toContain('In your words: Only on the sign-in page, <b>not</b> on the sign-out one')
    expect(row).toContain('&lt;b&gt;not&lt;/b&gt;')
    expect(row).not.toContain('<b>not</b>')
  })

  test('does not draw the options of an answered one as chips', async () => {
    expect(rowsOf(await drawer('ts-9016-pp')).get('qu-0011-bb')!).not.toContain('data-option')
  })

  test('draws no reading line while the bodies are on their way: the loading state waits (ts-0311-nv)', async () => {
    const world = flowWorld()
    const input = await inputOf(world, 'ts-9016-pp')
    const html = renderToString(
      <DrawerView
        now={TODAY}
        shown={input.shown}
        got={input.got}
        problem={null}
        data={input.data}
        board={null}
        shut={[]}
        changes={null}
        bodies={null}
        onFlip={noop}
        onOpenTask={noop}
        onOpenFile={noop}
        onClose={noop}
      />,
    )
    const row = words(rowsOf(html).get('qu-0011-bb')!)
    expect(row).not.toContain('Reading the answer')
    expect(row).not.toContain('No decision text is written.')
  })

  test('says so when a resolved question has no decision text', async () => {
    const world = flowWorld()
    world.bodies.delete('plan:qu-0011-bb')
    const row = words(rowsOf(await drawer('ts-9016-pp', world)).get('qu-0011-bb')!)
    expect(row).toContain('No decision text is written.')
  })
})

describe('a dropped decision', () => {
  test('reads "Dropped", with no answer and no chips', async () => {
    const row = rowsOf(await drawer('ts-9016-pp')).get('qu-0007-gg')!
    expect(words(row)).toContain('Dropped')
    expect(row).not.toContain('data-option')
    expect(row).not.toContain('Answer on the Overview')
  })
})

describe('a ruling and the one it replaces', () => {
  test('the ruling says "Replaces" and the id, which opens that task', async () => {
    const row = rowsOf(await drawer('ts-9016-pp')).get('qu-0013-ff')!
    expect(words(row)).toContain('Replaces qu-0008-ee')
    expect(row).toMatch(/<button[^>]*data-open="plan:qu-0008-ee"/)
  })

  test('the old one says "Superseded by" and the id, and its title is struck through', async () => {
    const row = rowsOf(await drawer('ts-9016-pp')).get('qu-0008-ee')!
    expect(words(row)).toContain('Superseded by qu-0013-ff')
    expect(row).toMatch(/<button[^>]*data-open="plan:qu-0013-ff"/)
    expect(row).toMatch(/<[a-z]+ [^>]*line-through[^>]*>Where is the gh token kept\?/)
  })

  test('a question that replaces nothing is not struck through', async () => {
    expect(rowsOf(await drawer('ts-9016-pp')).get('qu-0011-bb')!).not.toContain('line-through')
  })

  test('the id of each question opens its task', async () => {
    const row = rowsOf(await drawer('ts-9016-pp')).get('qu-0012-aa')!
    expect(row).toMatch(/<button[^>]*data-open="plan:qu-0012-aa"/)
  })
})

describe('a question the board does not hold', () => {
  test('is named by its id and its title from the link, with no options', async () => {
    const input = await inputOf(flowWorld(), 'ts-9016-pp')
    const gone = 'plan:qu-0012-aa'
    const data = {
      ...input.data,
      corpus: input.data.corpus.filter((each) => each.key !== gone),
      tasks: input.data.tasks.filter((each) => each.key !== gone),
    }
    const row = decisionsOf(input.got, data, null, TODAY).rows.find((each) => each.key === gone)!
    expect(row.title).toBe('Does the new logo go on the sign-in page?')
    expect(row.options).toEqual([])
    expect(row.state).toBe('open')
  })
})

describe('the answers a decision is read from', () => {
  test('are read with one task.bodies, for the answered ones, newest first', async () => {
    const world = flowWorld()
    await drawer('ts-9016-pp', world)
    expect(world.callsTo('task.bodies')).toEqual([
      {
        board: 'b-alpha',
        ids: ['plan:qu-0013-ff', 'plan:qu-0011-bb', 'plan:qu-0010-cc', 'plan:qu-0009-dd', 'plan:qu-0008-ee'],
      },
    ])
  })

  test('are not read for a task whose questions are all open', async () => {
    const world = flowWorld()
    await drawer('ts-9017-qq', world)
    expect(world.callsTo('task.bodies')).toEqual([])
  })

  test('are not read for a task with no question', async () => {
    const world = flowWorld()
    await drawer('ts-9014-nn', world)
    expect(world.callsTo('task.bodies')).toEqual([])
  })

  test('are the first 20 answered, with a line that says how many more are not shown', async () => {
    const world = flowWorld()
    const many = Array.from({ length: 22 }, (_, index) => {
      const id = `qu-${String(100 + index).padStart(4, '0')}-zz`
      world.bodies.set(`plan:${id}`, decisionBody(`Answer ${100 + index}`))
      return question(id, `Question ${100 + index}`, 'resolved', {
        fields: { options: ['Yes', 'No'], recommended: 'Yes', resolved_by: 'human:2026-12-01' },
        links: [{ type: 'informs', to: 'ts-9014-nn' }],
      })
    })
    world.listing = [...world.listing, ...many]
    const html = await drawer('ts-9014-nn', world)
    expect(TASK_BODIES_MAX).toBe(20)
    const [call] = world.callsTo('task.bodies') as { ids: string[] }[]
    expect(call?.ids).toHaveLength(20)
    expect(call?.ids[0]).toBe('plan:qu-0121-zz')
    expect(rowsOf(html).size).toBe(20)
    expect(words(partOf(html, 'decisions'))).toContain('2 more answered decisions are not shown')
  })

  test('are shown in full when there are exactly 20, with no such line', async () => {
    const world = flowWorld()
    const many = Array.from({ length: 20 }, (_, index) => {
      const id = `qu-${String(100 + index).padStart(4, '0')}-zz`
      world.bodies.set(`plan:${id}`, decisionBody('Yes'))
      return question(id, `Question ${index}`, 'resolved', {
        fields: { options: ['Yes', 'No'], recommended: 'Yes', resolved_by: 'human:2026-12-01' },
        links: [{ type: 'informs', to: 'ts-9014-nn' }],
      })
    })
    world.listing = [...world.listing, ...many]
    const html = await drawer('ts-9014-nn', world)
    expect(rowsOf(html).size).toBe(20)
    expect(words(partOf(html, 'decisions'))).not.toContain('not shown')
  })
})

describe('the decision text of a body', () => {
  test('is what the Decision section holds', () => {
    expect(decisionText('The question.\n\n## Decision\n\nThe keychain\n')).toBe('The keychain')
  })

  test('ends at the next heading, and keeps its own lines', () => {
    const body = '## Decision\n\nFirst line\nSecond line\n\n## Later\n\nNot this\n'
    expect(decisionText(body)).toBe('First line\nSecond line')
  })

  test('is null for a body with no Decision section, and for no body', () => {
    expect(decisionText('Just the question.\n')).toBeNull()
    expect(decisionText(null)).toBeNull()
    expect(decisionText(undefined)).toBeNull()
  })

  test('is null for a section with nothing in it', () => {
    expect(decisionText('## Decision\n\n')).toBeNull()
  })
})
