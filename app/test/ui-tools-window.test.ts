import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { FakeOwner } from '../src/owner/fake.ts'
import { type ToolsView, createUiStore, serveTools } from '../src/ui/index.ts'
import { LARDER_EPIC, LARDER_TASKS, larder } from './support/larder.ts'

// The window's answer to the endpoint over a fake owner (ts-0202-ab; S6 `test/mcp.test.ts`): a `ui_tools.request` event
// goes in, and a `ui_tools.reply` call comes out. What the page does with a real shell is in
// `browser/bridge-tools.spec.ts`.

const NOW = new Date('2026-11-15T10:00:00Z')
const FAR = NOW.getTime() + 10_000
const view: ToolsView = {
  scope: 'b-larder\nnull',
  tasks: LARDER_TASKS,
  ask: (id) => (id === 'ask-1' ? { agent: 'claude', model: 'haiku' } : null),
}

interface Setup {
  readonly owner: FakeOwner
  readonly store: ReturnType<typeof createUiStore>
  readonly stop: () => void
  /** Sends a `tools/call` as the shell would, and gives the params of the reply, or null when none was sent. */
  readonly send: (caller: string, name: string, args: unknown, deadline?: number) => unknown
}

async function served(over: Partial<ToolsView> = {}): Promise<Setup> {
  const owner = new FakeOwner().handle('ui_tools.reply', () => ({}))
  const store = createUiStore()
  const stop = await serveTools(owner, store, () => ({ ...view, ...over }), () => NOW)
  let n = 0
  const send = (caller: string, name: string, args: unknown, deadline = FAR) => {
    const requestId = `req-${(n += 1)}`
    const message = { jsonrpc: '2.0', id: n, method: 'tools/call', params: { name, arguments: args } }
    const before = owner.calls.length
    owner.push({ method: 'ui_tools.request', params: { requestId, caller, deadline, message } })
    return owner.calls.length > before ? owner.calls[owner.calls.length - 1]?.params : null
  }
  return { owner, store, stop, send }
}

const SET_VIEW = { surface: 'tasks', title: 'Larder', filter: { epic: [LARDER_EPIC] } }

describe('the window answers a tools/call', () => {
  test('a valid call is applied to the live state, and the reply is the MCP result with Collide text', async () => {
    const { store, send } = await served()
    const reply = send('ask-1', 'set_view', SET_VIEW)
    expect(reply).toEqual({
      requestId: 'req-1',
      content: [
        { type: 'text', text: expect.stringMatching(/^Done\. set_view: tasks filter .* The person can undo it\.$/) },
      ],
      isError: false,
    })
    expect(store.get().screen.tasks.filter.epics).toEqual([LARDER_EPIC])
    expect(store.get().chips).toHaveLength(1)
  })

  test('a refusal is isError with the reducer words, and applies nothing', async () => {
    const { store, send } = await served()
    send('ask-1', 'set_view', SET_VIEW)
    const before = store.get()
    const reply = send('ask-1', 'show_groups', {
      surface: 'tasks',
      title: 't',
      groups: [{ name: 'a', ids: ['plan:ts-9999-zz'], reason: 'r' }],
    }) as { isError: boolean; content: Array<{ text: string }> }
    expect(reply.isError).toBe(true)
    expect(reply.content[0]?.text).toBe(
      'Error: unknown task id plan:ts-9999-zz; nothing was shown. Call query for real ids.',
    )
    const surface = send('ask-1', 'set_view', { ...SET_VIEW, surface: 'settings' }) as typeof reply
    expect(surface.content[0]?.text).toContain('unknown surface "settings" for set_view; supported: tasks, tracks')
    expect(store.get()).toBe(before)
  })

  test('a Tracks set_view refuses task filter keys and accepts run filter keys', async () => {
    const { send } = await served()
    const reply = send('ask-1', 'set_view', { ...SET_VIEW, surface: 'tracks' }) as { content: Array<{ text: string }> }
    expect(reply.content[0]?.text).toContain('unknown filter key "epic"; known: status, task, workflow, ids')
    const ok = send('ask-1', 'set_view', { surface: 'tracks', title: 'Quick', filter: { workflow: ['collide/quick'] } }) as {
      isError: boolean
    }
    expect(ok.isError).toBe(false)
  })

  test('a query reads the tasks the window holds and changes no state', async () => {
    const { store, send } = await served()
    const reply = send('ask-1', 'query', { subject: 'tasks', filter: { ids: [larder(4)] } }) as {
      content: Array<{ text: string }>
    }
    expect(JSON.parse(reply.content[0]?.text ?? '').rows.map((row: { title: string }) => row.title)).toEqual([
      'Warn earlier about expiry',
    ])
    expect(store.get().chips).toEqual([])
  })

  test('the source of a change is the ask that made it, or `external` for a client of the token', async () => {
    const { store, send } = await served()
    send('ask-1', 'highlight', { surface: 'tasks', ids: [larder(1)] })
    send('external', 'highlight', { surface: 'tasks', ids: [larder(2)] })
    send('ask-9', 'highlight', { surface: 'tasks', ids: [larder(3)] })
    expect(store.get().chips.map((chip) => chip.source)).toEqual([
      { kind: 'agent', agent: 'claude', model: 'haiku' },
      { kind: 'external' },
      { kind: 'agent', agent: 'ask-9', model: 'unknown' },
    ])
  })

  test('the Tasks page is the view of the board and view shown: a filter does not carry over to another view', async () => {
    const owner = new FakeOwner().handle('ui_tools.reply', () => ({}))
    const store = createUiStore()
    let scope = 'b-larder\nnull'
    await serveTools(owner, store, () => ({ ...view, scope }), () => NOW)
    const push = (name: string, args: unknown, requestId: string) =>
      owner.push({
        method: 'ui_tools.request',
        params: {
          requestId,
          caller: 'ask-1',
          deadline: FAR,
          message: { method: 'tools/call', params: { name, arguments: args } },
        },
      })
    push('set_view', SET_VIEW, 'a')
    expect(store.get().screen.tasks.filter.epics).toEqual([LARDER_EPIC])
    scope = 'b-larder\nready'
    push('highlight', { surface: 'tasks', ids: [larder(1)] }, 'b')
    expect(store.get().screen.tasks.filter.epics).toEqual([])
    expect(store.get().screen.highlight.tasks?.ids).toEqual([larder(1)])
  })

  test('a request past its deadline is not answered, and its call is not applied', async () => {
    const { store, send } = await served()
    expect(send('ask-1', 'set_view', SET_VIEW, NOW.getTime() - 1)).toBeNull()
    expect(store.get().chips).toEqual([])
  })

  test('a message that is not a tools/call, or has no tool name, is refused as such', async () => {
    const { owner } = await served()
    const ask = (message: unknown) => {
      owner.push({
        method: 'ui_tools.request',
        params: { requestId: 'x', caller: 'external', deadline: FAR, message: message as never },
      })
      return (owner.calls[owner.calls.length - 1]?.params as { content: Array<{ text: string }> }).content[0]?.text
    }
    expect(ask({ method: 'tools/list' })).toBe('Error: only tools/call reaches the window')
    expect(ask({ method: 'tools/call', params: {} })).toBe('Error: tools/call needs the name of a tool')
    expect(ask({ method: 'tools/call', params: { name: 'launch' } })).toBe(
      'Error: unknown tool "launch"; known: query, set_view, show_groups, highlight, open',
    )
    expect(ask('hello')).toBe('Error: the request is not an object')
  })

  test('stops answering when stopped, and ignores events that are not requests', async () => {
    const { owner, send, stop } = await served()
    owner.push({ method: 'connection', params: { state: 'back' } } as never)
    expect(owner.calls).toEqual([])
    stop()
    expect(send('ask-1', 'set_view', SET_VIEW)).toBeNull()
  })
})

describe('tools/list from the committed manifest', () => {
  const manifest = JSON.parse(
    readFileSync(join(import.meta.dirname, '..', 'src-tauri', 'ui-tools-manifest.json'), 'utf8'),
  ) as Array<{ name: string }>

  test('names the five generic tools, none of which launches, accepts, edits or deletes', () => {
    expect(manifest.map((tool) => tool.name)).toEqual(['query', 'set_view', 'show_groups', 'highlight', 'open'])
  })
})
