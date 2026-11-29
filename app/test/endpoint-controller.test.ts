import { describe, expect, test } from 'vitest'
import { OwnerError } from '../src/owner/client.ts'
import { FakeOwner } from '../src/owner/fake.ts'
import type { UiToolsStatusResultOutput } from '../src/owner/generated.ts'
import { createEndpoint } from '../src/settings/endpoint-controller.ts'

// The endpoint card's controller over a fake owner (ts-0211-xg): it reads the token and URL once (`ui_tools.token`) and
// the status again and again (`ui_tools.status`), Reveal and the choice of snippet are its state, and Rotate is one
// call that puts the new token in place of the old. A refusal is kept in the shell's own words.

const URL_ = 'http://127.0.0.1:47613/mcp'
const OLD = 'old-token-0000000000000000'
const NEW = 'new-token-1111111111111111'

const IDLE: UiToolsStatusResultOutput = { window: true, clients: [] }

function rig(status: UiToolsStatusResultOutput = IDLE) {
  const world = { token: OLD, status, rotateRefusal: null as string | null, statusRefusal: null as string | null }
  const owner = new FakeOwner()
  owner.handle('ui_tools.token', () => ({ token: world.token, url: URL_ }))
  owner.handle('ui_tools.status', () => {
    if (world.statusRefusal !== null) throw new OwnerError(-32000, world.statusRefusal)
    return world.status
  })
  owner.handle('ui_tools.rotate', () => {
    if (world.rotateRefusal !== null) throw new OwnerError(-32603, world.rotateRefusal)
    world.token = NEW
    return { token: NEW }
  })
  const endpoint = createEndpoint({ owner })
  const calls = (method: string) => owner.calls.filter((call) => call.method === method)
  return { owner, world, endpoint, calls }
}

describe('loading', () => {
  test('reads the token and the URL once and the status once, with the first snippet chosen', async () => {
    const r = rig({ window: true, clients: [], lastCall: { atMs: 5, tool: 'query', caller: 'external' } })
    await r.endpoint.load()
    expect(r.calls('ui_tools.token')).toHaveLength(1)
    expect(r.calls('ui_tools.status')).toHaveLength(1)
    expect(r.endpoint.get()).toMatchObject({
      phase: 'ready',
      url: URL_,
      token: OLD,
      revealed: false,
      snippet: 'claude',
      tokenError: null,
      statusError: null,
      status: { window: true, lastCall: { tool: 'query' } },
    })
  })

  test('a status that is read again does not read the token again', async () => {
    const r = rig()
    await r.endpoint.load()
    r.world.status = { window: false, clients: [{ name: 'acme-mcp', atMs: 9 }] }
    await r.endpoint.refresh()
    await r.endpoint.refresh()
    expect(r.calls('ui_tools.token')).toHaveLength(1)
    expect(r.calls('ui_tools.status')).toHaveLength(3)
    expect(r.endpoint.get().status?.clients[0]?.name).toBe('acme-mcp')
  })

  test('a token the shell cannot give is its words, and the status still shows', async () => {
    const r = rig()
    r.owner.handle('ui_tools.token', () => {
      throw new OwnerError(-32603, 'the endpoint token is unavailable: the keychain is locked')
    })
    await r.endpoint.load()
    expect(r.endpoint.get()).toMatchObject({
      phase: 'ready',
      token: null,
      url: null,
      tokenError: 'the endpoint token is unavailable: the keychain is locked',
      status: { window: true },
    })
  })

  test('a status that cannot be read is its words, and the last one stays', async () => {
    const r = rig({ window: true, clients: [], lastCall: { atMs: 5, tool: 'open', caller: 'external' } })
    await r.endpoint.load()
    r.world.statusRefusal = 'the shell did not answer'
    await r.endpoint.refresh()
    expect(r.endpoint.get().statusError).toBe('the shell did not answer')
    expect(r.endpoint.get().status?.lastCall?.tool).toBe('open')
    r.world.statusRefusal = null
    await r.endpoint.refresh()
    expect(r.endpoint.get().statusError).toBeNull()
  })

  test('a listener with no URL leaves the URL null', async () => {
    const r = rig()
    r.owner.handle('ui_tools.token', () => ({ token: OLD }))
    await r.endpoint.load()
    expect(r.endpoint.get()).toMatchObject({ token: OLD, url: null })
  })
})

describe('Reveal and the snippet', () => {
  test('Reveal shows the token and Hide masks it again, with no call to the shell', async () => {
    const r = rig()
    await r.endpoint.load()
    r.endpoint.reveal(true)
    expect(r.endpoint.get().revealed).toBe(true)
    r.endpoint.reveal(false)
    expect(r.endpoint.get().revealed).toBe(false)
    expect(r.calls('ui_tools.token')).toHaveLength(1)
  })

  test('choosing a snippet keeps the choice, and a refresh does not undo it', async () => {
    const r = rig()
    await r.endpoint.load()
    r.endpoint.choose('opencode')
    await r.endpoint.refresh()
    expect(r.endpoint.get().snippet).toBe('opencode')
  })

  test('a listener is told when the state changes', async () => {
    const r = rig()
    let heard = 0
    r.endpoint.subscribe(() => {
      heard += 1
    })
    await r.endpoint.load()
    const afterLoad = heard
    r.endpoint.reveal(true)
    expect(afterLoad).toBeGreaterThan(0)
    expect(heard).toBe(afterLoad + 1)
  })
})

describe('Rotate', () => {
  test('is one call, puts the new token in place of the old and says so', async () => {
    const r = rig()
    await r.endpoint.load()
    expect(await r.endpoint.rotate()).toBeNull()
    expect(r.calls('ui_tools.rotate')).toHaveLength(1)
    expect(r.calls('ui_tools.rotate')[0]?.params).toBeUndefined()
    expect(r.endpoint.get()).toMatchObject({
      token: NEW,
      url: URL_,
      said: 'Rotated. The old token is refused from now on; the snippets show the new one.',
    })
    expect(r.calls('ui_tools.token')).toHaveLength(1)
  })

  test('keeps Reveal as it was', async () => {
    const r = rig()
    await r.endpoint.load()
    r.endpoint.reveal(true)
    await r.endpoint.rotate()
    expect(r.endpoint.get().revealed).toBe(true)
  })

  test('refused, it gives the shell words, keeps the old token and says nothing was rotated', async () => {
    const r = rig()
    await r.endpoint.load()
    r.world.rotateRefusal = 'the endpoint token is unavailable: the keychain is locked'
    expect(await r.endpoint.rotate()).toBe('the endpoint token is unavailable: the keychain is locked')
    expect(r.endpoint.get()).toMatchObject({ token: OLD, said: null })
  })

  test('the clients it names are the ones the status held before it', async () => {
    const r = rig({ window: true, clients: [{ name: 'acme-mcp', version: '0.4', atMs: 9 }] })
    await r.endpoint.load()
    await r.endpoint.rotate()
    expect(r.endpoint.get().status?.clients.map((client) => client.name)).toEqual(['acme-mcp'])
  })
})
