import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { OpForm } from '../src/drawer/OpForm.tsx'
import { heldVersion, Operations, RecordView, saidOf, sendOp } from '../src/drawer/Operations.tsx'
import { argsOf, fieldsOf } from '../src/drawer/ops.ts'
import type { OwnerClient } from '../src/owner/client.ts'
import { TasksWorld } from './support/tasks-world.ts'

// The drawer's operation forms and Record (ts-0387-wu), over a source with one argument of each type.

const OP = {
  name: 'everything',
  args: {
    type: 'object',
    properties: {
      note: { type: 'string', description: 'Why.' },
      status: { enum: ['ready', 'done'] },
      count: { type: 'integer' },
      size: { type: 'number' },
      urgent: { type: 'boolean' },
      options: { type: 'array', items: { type: 'string' } },
      extra: { type: 'object' },
    },
    required: ['status'],
  },
}

const noop = () => {}

describe('an op as a form', () => {
  test('has one field for each argument type, the required first', () => {
    expect(fieldsOf(OP).map((field) => [field.name, field.type])).toEqual([
      ['status', 'choice'],
      ['note', 'text'],
      ['count', 'integer'],
      ['size', 'number'],
      ['urgent', 'boolean'],
      ['options', 'list'],
      ['extra', 'json'],
    ])
  })

  test('sends each value as its declared type, and leaves out what is empty', () => {
    const typed = { status: 'done', note: '', count: '3', size: '1.5', urgent: 'false', options: 'a\n\nb', extra: '{"k":1}' }
    expect(argsOf(fieldsOf(OP), typed)).toEqual({
      args: { status: 'done', count: 3, size: 1.5, urgent: false, options: ['a', 'b'], extra: { k: 1 } },
    })
  })

  test.each([
    [{}, 'status is required.'],
    [{ status: 'done', count: '1.5' }, 'count takes a whole number.'],
    [{ status: 'done', size: 'big' }, 'size takes a number.'],
    [{ status: 'done', extra: '{' }, 'extra takes JSON.'],
  ])('says what is wrong with %o', (typed, error) => {
    expect(argsOf(fieldsOf(OP), typed)).toEqual({ error })
  })

  test('sends an empty required string only where the schema takes one', () => {
    const op = {
      name: 'move',
      args: {
        type: 'object',
        properties: {
          section: { type: 'string', maxLength: 40 },
          from: { type: 'string', minLength: 1 },
          note: { type: 'string' },
        },
        required: ['section', 'from'],
      },
    }
    expect(argsOf(fieldsOf(op), { from: 'a' })).toEqual({ args: { section: '', from: 'a' } })
    expect(argsOf(fieldsOf(op), {})).toEqual({ error: 'from is required.' })
  })

  test('draws a labelled control for every argument', () => {
    const html = renderToString(<OpForm op={OP} onSubmit={async () => null} />)
    expect(html.match(/<label/g)).toHaveLength(7)
    expect(html).toContain('<option value="ready">ready</option>')
    expect(html).toContain('Why.')
  })
})

describe('the drawer operations', () => {
  const operations = (ops: (typeof OP)[], create: typeof OP | null) =>
    renderToString(
      <Operations
        owner={new TasksWorld().owner}
        boardId="b-alpha"
        taskKey="plan:ts-0001-aa"
        ops={ops}
        create={create}
        stamp={null}
        onOpenTask={noop}
      />,
    )

  test('show a button for each declared op, and one for create', () => {
    const html = operations([OP], { ...OP, name: 'create' })
    expect(html).toContain('>everything</button>')
    expect(html).toContain('>create</button>')
  })

  test('show no button for a source that declares none', () => {
    expect(operations([], null)).not.toContain('<button')
  })

  test('say why nothing was applied', () => {
    expect(saidOf({ queued: { item: 'q', reason: 'a rebase is in progress' } })).toBe(
      'Waiting: a rebase is in progress',
    )
    expect(saidOf({ result: { outcome: 'refused', message: 'No.' } })).toBe('No.')
  })
})

describe('the version an op sends', () => {
  test('is the one from when the form opened, and is taken again after a conflict', async () => {
    let version = 'v1'
    const sent: unknown[] = []
    const owner = {
      rpc: async (method: string, params: { apply: { version?: string } }) => {
        if (method === 'task.get') return { task: { version } }
        sent.push(params.apply.version)
        return { result: { outcome: params.apply.version === version ? 'ok' : 'conflict' } }
      },
    } as unknown as OwnerClient
    const held = heldVersion(owner, 'b-alpha', 'plan:ts-0001-aa')
    version = 'v2' // An edit made while the person types.
    const send = () => sendOp(owner, 'b-alpha', 'plan:ts-0001-aa', 'move', {}, held)

    expect(saidOf(await send())).toBe('This task changed. Try again.')
    expect(saidOf(await send())).toBeNull()
    expect(sent).toEqual(['v1', 'v2'])
  })
})

describe('Record', () => {
  const view = (waits?: string) =>
    renderToString(
      <RecordView
        waiting={{ files: ['.collide/a.md', '.collide/b.md'], ...(waits ? { waits } : {}) }}
        said={null}
        recording={false}
        onRecord={noop}
        onCheck={noop}
      />,
    )

  test('shows the files it will commit', () => {
    const html = view()
    expect(html).toContain('.collide/a.md')
    expect(html).toContain('.collide/b.md')
    expect(html).not.toContain('disabled=""')
  })

  test('says why it waits on a busy root', () => {
    const html = view('a rebase is in progress in your checkout.')
    expect(html).toContain('a rebase is in progress')
    expect(html).toContain('disabled=""')
  })
})
