import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { DrawerView } from '../src/drawer/DrawerView.tsx'
import { type DrawerInput, flowOf, partsOf } from '../src/drawer/model.ts'
import { loadField } from '../src/field/load.ts'
import type { FieldWorld } from './support/field-world.ts'
import { flowWorld } from './support/worlds.ts'
import { TODAY } from './support/today.ts'

// What the drawer says of a task's own flow fields and links (ts-0281-um; notes 89 to 96 of the board mock), over the
// `field-flow` world, read over the wire the daemon gives. The words of the card are in `field-model.test.ts`.

const noop = () => {}

async function inputOf(world: FieldWorld, key: string): Promise<DrawerInput> {
  const data = await loadField(world.owner, 'b-alpha', null)
  const shown = data.tasks.find((each) => each.key === `plan:${key}`)!
  const got = await world.owner.rpc('task.get', { board: 'b-alpha', id: `plan:${key}` })
  return { shown, got, data, board: null, now: TODAY }
}

async function drawer(key: string, world: FieldWorld = flowWorld()): Promise<string> {
  const { shown, got, data } = await inputOf(world, key)
  return renderToString(
    <DrawerView
      now={TODAY}
      shown={shown}
      got={got}
      problem={null}
      data={data}
      board={{ name: 'alpha', line: 'main' }}
      shut={[]}
      changes={null}
      onFlip={noop}
      onOpenTask={noop}
      onOpenFile={noop}
      onClose={noop}
    />,
  )
}

/** The callouts of a drawer, each as its tone and its text. */
function calloutsOf(html: string): { tone: string; text: string }[] {
  const found = html.matchAll(/<div data-slot="callout" data-tone="(\w+)"[^>]*>(.*?)<\/div>/g)
  const words = (html: string) => html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim()
  return [...found].map((each) => ({ tone: each[1]!, text: words(each[2]!) }))
}

const partIds = (html: string) => [...html.matchAll(/data-part="([^"]+)"/g)].map((each) => each[1]!)

describe('the wait of a task in review', () => {
  test('on a person is a warning that says who set it and when it clears', async () => {
    const [wait] = calloutsOf(await drawer('ts-9001-aa'))
    expect(wait?.tone).toBe('warning')
    expect(wait?.text).toMatch(/^Waiting on you:\s*Pick the header colour .* then merge it/)
    expect(wait?.text).toContain('Set by you. It clears when the task leaves review.')
  })

  test('on an agent is info, and names the run that set it', async () => {
    const [wait] = calloutsOf(await drawer('ts-9002-bb'))
    expect(wait?.tone).toBe('info')
    expect(wait?.text).toMatch(/^Waiting on an agent:\s*The other run finishes the schema/)
    expect(wait?.text).toContain('Set by the agent of run r-7. It clears when the task leaves review.')
  })

  test('with no waiting_by says only when it clears', async () => {
    const [wait] = calloutsOf(await drawer('ts-9003-cc'))
    expect(wait?.tone).toBe('info')
    expect(wait?.text).toMatch(/^Waiting outside:\s*The vendor answers the ticket/)
    expect(wait?.text).toContain('It clears when the task leaves review.')
    expect(wait?.text).not.toContain('Set by')
  })

  test('is not drawn for a task that is not in review', async () => {
    expect(calloutsOf(await drawer('ts-9004-dd'))).toEqual([])
  })
})

describe('the work a done task leaves out', () => {
  test('is a warning that counts the items and says nothing is refused', async () => {
    const [note] = calloutsOf(await drawer('ts-9006-ff'))
    expect(note?.tone).toBe('warning')
    expect(note?.text).toContain('Done, with 3 items under Not done that no task carries.')
    expect(note?.text).toContain('The task stays done, and nothing is refused.')
    expect(note?.text).toContain('file each as a task that this one carries')
    expect(note?.text).toContain('name the heading Not done, by design')
  })

  test('says "item" for one', async () => {
    const world = flowWorld()
    world.edit('plan:ts-9006-ff', { fields: { not_carried: 1 } })
    const [note] = calloutsOf(await drawer('ts-9006-ff', world))
    expect(note?.text).toContain('Done, with 1 item under Not done that no task carries.')
  })

  test('is not drawn for a task that left nothing out, or that is not done', async () => {
    expect(calloutsOf(await drawer('ts-9007-gg'))).toEqual([])
    expect(calloutsOf(await drawer('ts-9005-ee'))).toEqual([])
  })
})

describe('the reason a task moved', () => {
  test('a reopened task says where it came from, why, who and when', async () => {
    const [note] = calloutsOf(await drawer('ts-9008-hh'))
    expect(note?.tone).toBe('info')
    expect(note?.text).toMatch(/^Reopened from Done:\s*The fix broke the build/)
    expect(note?.text).toContain('By you, Saturday.')
  })

  test('a reopened task with no reason has no callout', async () => {
    expect(calloutsOf(await drawer('ts-9009-ii'))).toEqual([])
  })

  test('a dropped task says it was dropped from where it was', async () => {
    const [note] = calloutsOf(await drawer('ts-9010-jj'))
    expect(note?.text).toMatch(/^Dropped from Ready:\s*folded into ts-9011-kk/)
    expect(note?.text).toContain('By the agent of run r-3, Sunday.')
  })

  test('any other move says it moved', async () => {
    const callouts = calloutsOf(await drawer('ts-9015-oo'))
    expect(callouts[1]?.text).toMatch(/^Moved from Active:\s*The tests pass/)
    expect(callouts[1]?.text).toContain('By the agent of run r-4.')
  })

  test('without moved_by there is no second line', async () => {
    const world = flowWorld()
    world.edit('plan:ts-9008-hh', { fields: { moved_from: 'done', reason: 'It broke' } })
    const [note] = calloutsOf(await drawer('ts-9008-hh', world))
    expect(note?.text).toMatch(/^Reopened from Done:\s*It broke$/)
  })

  test('an id in the reason is a link that opens that task', async () => {
    const html = await drawer('ts-9010-jj')
    expect(html).toMatch(/<button[^>]*data-open="plan:ts-9011-kk"[^>]*>ts-9011-kk<\/button>/)
  })

  test('an id of no task on the board is plain text', async () => {
    const world = flowWorld()
    world.edit('plan:ts-9008-hh', { fields: { moved_from: 'done', reason: 'see ts-1234-zz', moved_by: 'person' } })
    const html = await drawer('ts-9008-hh', world)
    expect(html).toContain('see ts-1234-zz')
    expect(html).not.toContain('data-open="plan:ts-1234-zz"')
  })

  test('markup in a reason is text', async () => {
    const world = flowWorld()
    const reason = '<img src=x onerror=alert(1)> and <b>bold</b>'
    world.edit('plan:ts-9008-hh', { fields: { moved_from: 'done', reason, moved_by: 'person' } })
    const html = await drawer('ts-9008-hh', world)
    expect(html).toContain('&lt;img src=x onerror=alert(1)&gt;')
    expect(html).not.toContain('<img')
  })
})

describe('the order of the callouts', () => {
  test('is the wait, then what is left out, then the move', async () => {
    const world = flowWorld()
    const review = await inputOf(world, 'ts-9015-oo')
    expect(flowOf(review).map((each) => each.id)).toEqual(['wait', 'moved'])
    world.edit('plan:ts-9006-ff', { fields: { not_carried: 2, moved_from: 'active', reason: 'Slipped' } })
    const done = await inputOf(world, 'ts-9006-ff')
    expect(flowOf(done).map((each) => each.id)).toEqual(['not-carried', 'moved'])
  })

  test('the callouts are drawn above the first part, and below the header', async () => {
    const html = await drawer('ts-9015-oo')
    expect(html.indexOf('>Close<')).toBeLessThan(html.indexOf('data-slot="callout"'))
    expect(html.indexOf('data-slot="callout"')).toBeLessThan(html.indexOf('data-part='))
  })
})

describe('the link parts', () => {
  test('Carries counts the open tasks it carries, and lists each', async () => {
    const html = await drawer('ts-9005-ee')
    expect(partIds(html)).toContain('carries')
    expect(html).toMatch(/Carries<\/span>.*2 of 3 open/)
    expect(html).toContain('data-open="plan:ts-9011-kk"')
    expect(html).toContain('data-open="plan:ts-9007-gg"')
  })

  test('Carried by and Absorbed name the tasks that point at this one', async () => {
    const html = await drawer('ts-9011-kk')
    expect(partIds(html)).toEqual(expect.arrayContaining(['carried-by', 'absorbed']))
    expect(html).toContain('data-open="plan:ts-9005-ee"')
    expect(html).toContain('data-open="plan:ts-9010-jj"')
  })

  test('Folded into names the task a fold went into', async () => {
    const html = await drawer('ts-9010-jj')
    expect(partIds(html)).toContain('folded-into')
    expect(html).toContain('data-open="plan:ts-9011-kk"')
  })

  test('Supersedes and Superseded by name each other', async () => {
    expect(partIds(await drawer('ts-9013-mm'))).toEqual(expect.arrayContaining(['supersedes', 'carried-by']))
    expect(partIds(await drawer('ts-9012-ll'))).toContain('superseded-by')
  })

  test('the parts hold their own links, and Links holds the others', async () => {
    const world = flowWorld()
    world.edit('plan:ts-9014-nn', { links: [{ type: 'informs', to: 'ts-9011-kk' }] })
    world.linkTypes.get('plan')!.push({ name: 'informs', dir: 'out', blocking: false, inverse: 'informed by' })
    const ids = partIds(await drawer('ts-9011-kk', world))
    expect(ids).toEqual(expect.arrayContaining(['carried-by', 'absorbed', 'links']))
    const own = partIds(await drawer('ts-9005-ee', world))
    expect(own).not.toContain('links')
  })

  test('a task with none of these has none of the parts', async () => {
    const html = await drawer('ts-9014-nn')
    expect(partIds(html).filter((id) => /carr|fold|absorb|supersed/.test(id))).toEqual([])
    expect(calloutsOf(html)).toEqual([])
    expect(html).not.toContain('data-slot="callout"')
  })
})

describe('the parts the model lists', () => {
  test('the new part ids exist only when they have a row, after Unblocks', async () => {
    const world = flowWorld()
    const some = partsOf(await inputOf(world, 'ts-9005-ee')).map((each) => each.id)
    expect(some.slice(0, 3)).toEqual(['waits', 'unblocks', 'carries'])
    const none = partsOf(await inputOf(world, 'ts-9014-nn')).map((each) => each.id)
    expect(none).not.toContain('carries')
    expect(none).not.toContain('carried-by')
  })

  test('Carries has its count in the note and Carried by has none', async () => {
    const parts = partsOf(await inputOf(flowWorld(), 'ts-9005-ee'))
    expect(parts.find((each) => each.id === 'carries')).toMatchObject({ title: 'Carries', note: '2 of 3 open' })
    const by = partsOf(await inputOf(flowWorld(), 'ts-9011-kk')).find((each) => each.id === 'carried-by')
    expect(by?.title).toBe('Carried by')
    expect(by?.note ?? null).toBeNull()
  })
})
