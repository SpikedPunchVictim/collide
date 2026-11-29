import { describe, expect, test } from 'vitest'
import { FakeOwner } from '../src/owner/fake.ts'
import { OwnerError } from '../src/owner/client.ts'
import type { TaskOutput } from '../src/owner/generated.ts'
import {
  type AskLookup,
  type CallContext,
  type ToolReply,
  type ToolsView,
  answerToolCall,
  corpusOf,
  createUiStore,
  serveTools,
} from '../src/ui/index.ts'
import { task } from './support/field-world.ts'

// `query` at scale (ts-0207-en; 0.11 "A page fits under the output cap"; R5): over a board of 1,500 tasks the agent
// reads pages, never the whole board, and a body only by id. The tasks are made here, the same each run.

const at = '2026-11-29T10:00:00Z'
const SCOPE = 'b-scale\nnull'
const COUNT = 1500

/** The MCP output cap (0.3), and what a page must stay under by the estimate, which is the bytes divided by three. */
const CAP = 25_000
const PAGE_TOKENS = 20_000
const bytesOf = (text: string) => new TextEncoder().encode(text).length
const estimate = (text: string) => bytesOf(text) / 3
const stricter = (text: string) => bytesOf(text) / 2.5

const WORDS = ['stock', 'expiry', 'quantity', 'shopping', 'report', 'import', 'export', 'reminder', 'barcode', 'recipe']
const key = (n: number) => `plan:ts-${String(n).padStart(4, '0')}-s${String.fromCharCode(97 + (n % 26))}`
const epic = (n: number) => `plan:ep-${String(1 + (n % 10)).padStart(3, '0')}-ee`

/** 1,500 tasks: titles of different lengths, one to three labels, ten epics, and most wait on an earlier task. */
const TASKS: readonly TaskOutput[] = Array.from({ length: COUNT }, (_, index) => {
  const n = index + 1
  const title = Array.from({ length: 4 + (n % 9) }, (_, w) => WORDS[(n * 7 + w * 3) % WORDS.length]).join(' ')
  return task(key(n), `${title} (${n})`, n % 3 === 0 ? 'done' : 'ready', n % 3 === 0 ? 'done' : 'ready', {
    collections: [epic(n)],
    labels: Array.from({ length: 1 + (n % 3) }, (_, l) => `area-${(n + l) % 12}`),
    links: n > 2 ? [{ type: 'blocked-by', to: key(n - 1 - (n % 2)) }] : [],
  })
})

const ASKS: Readonly<Record<string, ReturnType<AskLookup>>> = {
  'ask-1': { agent: 'claude', model: 'haiku' },
  'ask-red': { agent: 'acp', model: 'm' },
}
const ask: AskLookup = (id: string) => ASKS[id] ?? null

function window(tasks: readonly TaskOutput[] = TASKS) {
  const store = createUiStore()
  store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(tasks) })
  store.dispatch({ type: 'user/field_scoped', scope: SCOPE })
  return store
}

type QueryOver = Partial<CallContext> & {
  tasks?: readonly TaskOutput[]
  caller?: string
  /** The flag on the request: the one source of whether a caller's bodies are withheld (`ts-0209-kb`). */
  withheld?: boolean
}

function query(args: unknown, over: QueryOver = {}) {
  const tasks = over.tasks ?? TASKS
  const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'query', arguments: args } }
  const call = { caller: over.caller ?? 'ask-1', message, withheld: over.withheld }
  return answerToolCall(window(tasks), call, { tasks, at, ask, ...over })
}

const text = (reply: ToolReply) => reply.content[0]?.text ?? ''
type Page = {
  total: number
  returned: number
  more: number
  next_cursor?: string
  rows: Array<Record<string, unknown>>
}
function page(args: unknown, over?: QueryOver): Page {
  const reply = query(args, over)
  expect(reply.isError, text(reply)).toBe(false)
  return JSON.parse(text(reply))
}
function refused(args: unknown, over?: Parameters<typeof query>[1]): string {
  const reply = query(args, over)
  expect(reply.isError, text(reply)).toBe(true)
  expect(text(reply)).toMatch(/^Error: /)
  return text(reply)
}

/** Reads every page of a query, as an agent would, with the largest limit. */
function walk(args: Record<string, unknown>): string[] {
  const pages: string[] = []
  let cursor: string | undefined
  do {
    const reply = query({ subject: 'tasks', limit: 500, ...args, ...(cursor === undefined ? {} : { cursor }) })
    expect(reply.isError, text(reply)).toBe(false)
    pages.push(text(reply))
    cursor = (JSON.parse(text(reply)) as Page).next_cursor
  } while (cursor !== undefined && pages.length < 100)
  return pages
}

describe('the fixture', () => {
  test('is 1,500 tasks that are far more than one page, so paging is needed', () => {
    expect(TASKS).toHaveLength(COUNT)
    expect(new Set(TASKS.map((each) => each.key)).size).toBe(COUNT)
    const everything = JSON.stringify(TASKS.map((each) => ({ id: each.key, title: each.title, labels: each.labels })))
    expect(estimate(everything)).toBeGreaterThan(PAGE_TOKENS)
  })
})

describe('query pages a large board', () => {
  test('the pages together hold every row once, in the board order', () => {
    const rows = walk({}).flatMap((each) => (JSON.parse(each) as Page).rows.map((row) => row.id))
    expect(rows).toEqual(TASKS.map((each) => each.key))
  })

  test('the pages of a filter hold each matching row once, and total says how many there are', () => {
    const pages = walk({ filter: { status: ['done'] } }).map((each) => JSON.parse(each) as Page)
    expect(pages.every((each) => each.total === COUNT / 3)).toBe(true)
    expect(pages.flatMap((each) => each.rows.map((row) => row.id))).toEqual(
      TASKS.filter((each) => each.state.status === 'done').map((each) => each.key),
    )
  })

  test('a page ends before 20,000 estimated tokens, and the cursor goes on, though the limit is 500', () => {
    const pages = walk({})
    expect(pages.length).toBeGreaterThan(1)
    for (const each of pages.slice(0, -1)) {
      const parsed = JSON.parse(each) as Page
      expect(parsed.returned).toBeLessThan(500)
      expect(parsed.next_cursor).toEqual(expect.any(String))
      expect(parsed.more).toBeGreaterThan(0)
    }
    expect(JSON.parse(pages.at(-1) ?? '{}').next_cursor).toBeUndefined()
  })

  test('every page is under 20,000 tokens by the estimate, and under the 25,000 cap by the stricter count', () => {
    const pages = walk({})
    const estimates = pages.map(estimate)
    const stricters = pages.map(stricter)
    expect(Math.max(...estimates)).toBeLessThan(PAGE_TOKENS)
    expect(Math.max(...stricters)).toBeLessThan(CAP)
  })

  test('no page has a body unless one is asked for', () => {
    const rows = walk({}).flatMap((each) => (JSON.parse(each) as Page).rows)
    expect(rows.some((row) => 'body' in row || 'body_bytes' in row)).toBe(false)
  })

  test('a limit under the size ends the page at the limit', () => {
    const result = page({ subject: 'tasks', limit: 7 })
    expect(result).toMatchObject({ total: COUNT, returned: 7, more: COUNT - 7 })
    expect(result.next_cursor).toEqual(expect.any(String))
  })

  test('the last page has no next_cursor, and a query that fits in one page has none', () => {
    const result = page({ subject: 'tasks', filter: { ids: [key(5), key(9)] } })
    expect(result).toMatchObject({ total: 2, returned: 2, more: 0 })
    expect('next_cursor' in result).toBe(false)
  })

  test('a cursor goes on after its row even when the limit differs', () => {
    const first = page({ subject: 'tasks', limit: 3 })
    const second = page({ subject: 'tasks', limit: 2, cursor: first.next_cursor })
    expect(second.rows.map((row) => row.id)).toEqual([key(4), key(5)])
  })
})

describe('fields', () => {
  test('give the keys asked for, and the id with them, so a page can be followed', () => {
    const result = page({ subject: 'tasks', limit: 2, fields: ['status', 'title'] })
    expect(result.rows[0]).toEqual({ id: key(1), title: TASKS[0]?.title, status: 'ready' })
  })

  test('give only the id when only the id is asked for, and make the pages shorter in bytes', () => {
    const slim = page({ subject: 'tasks', limit: 500, fields: ['id'] })
    expect(Object.keys(slim.rows[0] ?? {})).toEqual(['id'])
    expect(slim.returned).toBeGreaterThan(page({ subject: 'tasks', limit: 500 }).returned)
  })

  test('refuse a key that is not a field, and list the fields', () => {
    expect(refused({ subject: 'tasks', fields: ['id', 'colour'] })).toContain(
      'unknown field "colour" for query; known: id, title, epic, status, labels, source, depends_on, body',
    )
  })

  test('refuse fields that are not a list of text', () => {
    expect(refused({ subject: 'tasks', fields: 'id' })).toContain('fields must be a list of text')
  })
})

describe('a body', () => {
  const SHORT = 'A short body.'
  const LONG = 'x'.repeat(5000)
  // Two bytes a letter, so a cut at 2,048 bytes lands between letters and never inside one.
  const WIDE = 'é'.repeat(1500)
  const bodies = new Map<string, string | null>([
    [key(1), SHORT],
    [key(2), LONG],
    [key(3), WIDE],
    [key(4), null],
  ])
  const ask4 = (ids: string[]) => ({ subject: 'tasks', filter: { ids }, fields: ['id', 'body'] })

  test('comes by id, whole when it is under 2 KB, with its size', () => {
    const [row] = page(ask4([key(1)]), { bodies }).rows
    expect(row).toEqual({ id: key(1), body: SHORT, body_bytes: SHORT.length, body_cut: false })
  })

  test('is cut at 2 KB, with its full size shown', () => {
    const [row] = page(ask4([key(2)]), { bodies }).rows
    expect(row).toMatchObject({ id: key(2), body_bytes: 5000, body_cut: true })
    expect(bytesOf(String(row?.body))).toBe(2048)
  })

  test('is cut between letters, never inside one', () => {
    const [row] = page(ask4([key(3)]), { bodies }).rows
    expect(row).toMatchObject({ body_bytes: 3000, body_cut: true })
    expect(bytesOf(String(row?.body))).toBe(2048)
    expect(String(row?.body)).not.toContain('�')
  })

  test('is null for a task that has none', () => {
    const [row] = page(ask4([key(4)]), { bodies }).rows
    expect(row).toEqual({ id: key(4), body: null })
  })

  test('is left out of the rows when it is not in fields, even for ids', () => {
    const [row] = page({ subject: 'tasks', filter: { ids: [key(1)] } }, { bodies }).rows
    expect(row && 'body' in row).toBe(false)
  })

  test('is asked for 20 ids at most, and 21 is refused with the limit named', () => {
    const twenty = TASKS.slice(0, 20).map((each) => each.key)
    expect(page(ask4(twenty), { bodies }).returned).toBe(20)
    const reason = refused(ask4(TASKS.slice(0, 21).map((each) => each.key)), { bodies })
    expect(reason).toContain('a body is returned for at most 20 ids')
    expect(reason).toContain('the filter names 21')
  })

  test('is refused when the filter names no ids, with what to do', () => {
    expect(refused({ subject: 'tasks', fields: ['body'] }, { bodies })).toContain(
      'a body is returned only for ids: name at most 20 in filter.ids',
    )
  })

  test('is kept to a page even for 20 long bodies', () => {
    const many = new Map(TASKS.slice(0, 20).map((each) => [each.key, LONG] as const))
    const reply = query(ask4([...many.keys()]), { bodies: many })
    expect(estimate(text(reply))).toBeLessThan(PAGE_TOKENS)
    expect(stricter(text(reply))).toBeLessThan(CAP)
  })
})

describe('a caller whose bodies are withheld', () => {
  const bodies = new Map<string, string | null>([[key(1), 'A secret body.']])

  test('gets no body, whatever fields says, and is told so', () => {
    const result = page({ subject: 'tasks', filter: { ids: [key(1)] }, fields: ['id', 'title', 'body'] }, {
      bodies,
      caller: 'ask-red',
      withheld: true,
    })
    expect(result.rows[0]).toEqual({ id: key(1), title: TASKS[0]?.title })
    expect(JSON.stringify(result)).not.toContain('secret')
    expect(result).toMatchObject({ note: 'bodies are withheld from this caller' })
  })

  test('is not refused for 21 ids, since no body is read', () => {
    const ids = TASKS.slice(0, 21).map((each) => each.key)
    const result = page({ subject: 'tasks', filter: { ids }, fields: ['body'] }, {
      bodies,
      caller: 'ask-red',
      withheld: true,
    })
    expect(result.returned).toBe(21)
  })

  test('is taken from the request alone: an ask the window lists gets its body when the request has no flag', () => {
    const args = { subject: 'tasks', filter: { ids: [key(1)] }, fields: ['body'] }
    const result = page(args, { bodies, caller: 'ask-red' })
    expect(result.rows[0]?.body).toBe('A secret body.')
  })

  test('is never an external caller, whatever the request says', () => {
    const result = page(
      { subject: 'tasks', filter: { ids: [key(1)] }, fields: ['body'] },
      { bodies, caller: 'external', withheld: true },
    )
    expect(result.rows[0]?.body).toBe('A secret body.')
    expect('note' in result).toBe(false)
  })

  test('leaves the others alone: the same call from another ask gets the body', () => {
    const result = page({ subject: 'tasks', filter: { ids: [key(1)] }, fields: ['body'] }, { bodies })
    expect(result.rows[0]?.body).toBe('A secret body.')
    expect('note' in result).toBe(false)
  })
})

describe('a cursor', () => {
  test('from another filter is refused, with plain text', () => {
    const first = page({ subject: 'tasks', limit: 5, filter: { status: ['ready'] } })
    expect(refused({ subject: 'tasks', limit: 5, filter: { status: ['done'] }, cursor: first.next_cursor })).toBe(
      'Error: the cursor is from a different filter; call query again without a cursor',
    )
  })

  test('from the same filter written in another order is taken', () => {
    const first = page({ subject: 'tasks', limit: 5, filter: { label: ['area-1', 'area-2'] } })
    const reordered = { label: ['area-2', 'area-1'] }
    const next = page({ subject: 'tasks', limit: 5, filter: reordered, cursor: first.next_cursor })
    expect(next.rows).toHaveLength(5)
  })

  test('that is garbled is refused, and so is one that is not text', () => {
    const message = 'Error: the cursor is not one that query gave; call query again without a cursor'
    for (const cursor of ['nonsense', '', '!!!!', 'bm9wZQ']) {
      expect(refused({ subject: 'tasks', cursor })).toBe(message)
    }
    expect(refused({ subject: 'tasks', cursor: 12 })).toContain('cursor must be text')
  })

  test('that is stale is refused: its row is no longer there', () => {
    const first = page({ subject: 'tasks', limit: 5 })
    const without = TASKS.filter((each) => each.key !== key(5))
    expect(refused({ subject: 'tasks', cursor: first.next_cursor }, { tasks: without })).toBe(
      'Error: the cursor is stale, its task is no longer there; call query again without a cursor',
    )
  })

  test('is not made of an offset: a task added before the cursor leaves the next page as it was', () => {
    const first = page({ subject: 'tasks', limit: 5 })
    const extra = task('plan:ts-0000-sz', 'Added early', 'ready', 'ready')
    const next = page({ subject: 'tasks', limit: 3, cursor: first.next_cursor }, { tasks: [extra, ...TASKS] })
    expect(next.rows.map((row) => row.id)).toEqual([key(6), key(7), key(8)])
  })
})

describe('the window serves a body from the owner', () => {
  const NOW = new Date(at)
  const view: ToolsView = { scope: SCOPE, board: 'b-scale', tasks: TASKS.slice(0, 40), ask }

  async function served(over: Partial<ToolsView> = {}) {
    const owner = new FakeOwner()
      .handle('ui_tools.reply', () => ({}))
      .handle('task.get', (params) => ({
        task: { ...TASKS[0]!, key: params.id, body: `Body of ${params.id}` },
        links: [],
        copies: [],
        runs: [],
        ops: [],
        link_types: [],
      }) as never)
    await serveTools(owner, createUiStore(), () => ({ ...view, ...over }), () => NOW)
    const send = async (caller: string, args: unknown, withheld?: boolean) => {
      const before = owner.calls.length
      const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'query', arguments: args } }
      const deadline = NOW.getTime() + 10_000
      const params = { requestId: 'r1', caller, deadline, message, ...(withheld ? { withheld } : {}) }
      owner.push({ method: 'ui_tools.request', params })
      await new Promise((resolve) => setTimeout(resolve, 0))
      const reply = owner.calls.slice(before).find((call) => call.method === 'ui_tools.reply')
      return { reply: reply?.params as { isError: boolean; content: Array<{ text: string }> } | undefined, owner }
    }
    return { owner, send }
  }

  test('reads each body asked for with task.get, for the board the window shows', async () => {
    const { owner, send } = await served()
    const ids = [key(2), key(3)]
    const { reply } = await send('ask-1', { subject: 'tasks', filter: { ids }, fields: ['id', 'body'] })
    expect(reply?.isError).toBe(false)
    expect(JSON.parse(reply?.content[0]?.text ?? '').rows).toEqual([
      { id: key(2), body: `Body of ${key(2)}`, body_bytes: `Body of ${key(2)}`.length, body_cut: false },
      { id: key(3), body: `Body of ${key(3)}`, body_bytes: `Body of ${key(3)}`.length, body_cut: false },
    ])
    expect(owner.calls.filter((call) => call.method === 'task.get').map((call) => call.params)).toEqual([
      { board: 'b-scale', id: key(2) },
      { board: 'b-scale', id: key(3) },
    ])
  })

  test('reads no body for a query that asks for none, and answers at once', async () => {
    const { owner, send } = await served()
    const { reply } = await send('ask-1', { subject: 'tasks', limit: 3 })
    expect(JSON.parse(reply?.content[0]?.text ?? '').returned).toBe(3)
    expect(owner.calls.some((call) => call.method === 'task.get')).toBe(false)
  })

  test('reads no body for a caller whose bodies are withheld', async () => {
    const { owner, send } = await served()
    const body = { subject: 'tasks', filter: { ids: [key(2)] }, fields: ['id', 'body'] }
    const { reply } = await send('ask-red', body, true)
    expect(JSON.parse(reply?.content[0]?.text ?? '').rows).toEqual([{ id: key(2) }])
    expect(owner.calls.some((call) => call.method === 'task.get')).toBe(false)
  })

  test('says so when a body could not be read, and sends no rows', async () => {
    const { owner, send } = await served()
    owner.handle('task.get', () => {
      throw new OwnerError(-32000, 'the daemon is busy')
    })
    const { reply } = await send('ask-1', { subject: 'tasks', filter: { ids: [key(2)] }, fields: ['body'] })
    expect(reply).toMatchObject({ isError: true })
    expect(reply?.content[0]?.text).toBe('Error: a body could not be read: the daemon is busy')
  })

  test('refuses a body when no board is open', async () => {
    const { send } = await served({ board: null })
    const { reply } = await send('ask-1', { subject: 'tasks', filter: { ids: [key(2)] }, fields: ['body'] })
    expect(reply).toMatchObject({ isError: true })
    expect(reply?.content[0]?.text).toBe('Error: no board is open, so no body can be read')
  })
})
