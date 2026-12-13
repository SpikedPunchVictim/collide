// The endpoint card of the Agents page over the real shell and the real daemon, on a temp root (ts-0211-xg): the four
// snippets are read from the page as text, the URL and the token are parsed out of each, and each is used against the
// endpoint over loopback the way a client would use it: `initialize`, `tools/list` and a `tools/call` the page answers.
// Then Rotate: every snippet shows the new token, the new one works, and the old one is refused in all four forms.
// Nothing launches an agent: the client is this test. No token is printed, and none may be in a log of the world.
import { type Locator, type Page } from '@playwright/test'
import { SNIPPETS, type SnippetKind } from '../src/settings/endpoint-snippets.ts'
import { type Parsed, parseSnippet } from '../test/support/snippet-parse.ts'
import { expect, test } from './support/fixtures.ts'
import { WITHIN, fill, openBoard, start } from './support/octo-board.ts'
import type { World } from './support/world.ts'

const endpoint = (page: Page): Locator => page.locator('div[data-slot="card"][aria-label="Collide\'s endpoint"]')

async function openAgents(page: Page) {
  await page.getByRole('button', { name: 'Settings' }).click()
  await page.getByRole('tab', { name: 'Agents' }).click()
  await expect(page.getByRole('heading', { name: 'claude-haiku' })).toBeVisible({ timeout: WITHIN })
  await expect(endpoint(page)).toContainText('Connected: this window', { timeout: WITHIN })
}

/** The four snippets as the page shows them, with the token revealed. Each is parsed the way a client parses it. */
async function snippetsOf(card: Locator): Promise<Record<SnippetKind, Parsed>> {
  const parsed = {} as Record<SnippetKind, Parsed>
  for (const { kind, label } of SNIPPETS) {
    await card.getByRole('button', { name: label, exact: true }).click()
    const text = await card.getByLabel(`The ${label} snippet`).textContent()
    parsed[kind] = parseSnippet(kind, text ?? '')
  }
  return parsed
}

/** One JSON-RPC request the way the snippet says to send it: the bearer header, or the token as the last path part. */
async function post(kind: SnippetKind, found: Parsed, method: string, params: unknown) {
  const address = kind === 'url' ? `${found.url}/${encodeURIComponent(found.token)}` : found.url
  const headers: Record<string, string> = { 'content-type': 'application/json' }
  if (kind !== 'url') headers.authorization = `Bearer ${found.token}`
  const answer = await fetch(address, {
    method: 'POST',
    headers,
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
  })
  return { status: answer.status, body: (await answer.json().catch(() => null)) as null | Record<string, any> }
}

const CLIENT = (kind: SnippetKind) => ({ name: `snippet-${kind}`, version: '1.0' })

async function use(kind: SnippetKind, found: Parsed) {
  const started = await post(kind, found, 'initialize', {
    protocolVersion: '2025-03-26',
    capabilities: {},
    clientInfo: CLIENT(kind),
  })
  expect(started.status, `${kind} initialize`).toBe(200)
  expect(started.body?.result?.serverInfo, `${kind} initialize`).toBeDefined()
  const listed = await post(kind, found, 'tools/list', {})
  expect(listed.body?.result?.tools.map((tool: { name: string }) => tool.name), `${kind} tools/list`).toEqual([
    'query',
    'set_view',
    'show_groups',
    'highlight',
    'open',
  ])
  const called = await post(kind, found, 'tools/call', { name: 'query', arguments: { subject: 'tasks' } })
  expect(called.body?.result?.isError, `${kind} tools/call`).toBeFalsy()
  const rows = JSON.parse(called.body?.result?.content[0].text).rows as Array<{ title: string }>
  expect(rows.map((row) => row.title), `${kind} tools/call`).toContain('Write the parser')
}

async function refused(kind: SnippetKind, found: Parsed) {
  const answer = await post(kind, found, 'tools/list', {})
  expect(answer.status, `${kind} with the old token`).toBe(401)
  expect(answer.body?.result, `${kind} with the old token`).toBeUndefined()
}

async function ready(startWorld: Parameters<typeof start>[0], openPage: (world: World) => Promise<Page>) {
  const world = await start(startWorld)
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  // The page has read the board, so a query is answered from its tasks.
  await expect(page.getByRole('button', { name: /Write the parser/ })).toBeVisible({ timeout: WITHIN })
  await openAgents(page)
  return { world, page, card: endpoint(page) }
}

test('each snippet, parsed out of the page, works against the endpoint; Rotate ends the old token in all four', async ({
  startWorld,
  openPage,
}) => {
  const { world, page, card } = await ready(startWorld, openPage)
  await expect(card).toContainText('No client has called yet.')
  await card.getByRole('button', { name: 'Reveal the token' }).click()
  const before = await snippetsOf(card)

  const port = await world.uiToolsPort()
  const { token } = await world.rpc<{ token: string }>('ui_tools.token')
  for (const { kind } of SNIPPETS) {
    expect(before[kind].url, kind).toBe(`http://127.0.0.1:${port}/mcp`)
    expect(before[kind].token === token, `${kind} holds the token the shell holds`).toBe(true)
  }
  for (const { kind } of SNIPPETS) await use(kind, before[kind])

  // The calls are the card's facts: each client by the name it gave, marked unverified, and the last call.
  for (const { kind } of SNIPPETS) {
    await expect(card.getByRole('row', { name: new RegExp(`snippet-${kind} 1.0`) })).toContainText('unverified')
  }
  await expect(card).toContainText(/Today \d\d:\d\d · query · from a client you run/)
  await expect(card).toContainText('Connected: this window')

  // Rotate asks first and names the clients seen.
  await card.getByRole('button', { name: 'Rotate the token…' }).click()
  const dialog = page.getByRole('dialog', { name: 'Rotate the endpoint token?' })
  for (const { kind } of SNIPPETS) await expect(dialog).toContainText(`snippet-${kind} 1.0`)
  await dialog.getByRole('button', { name: 'Rotate the token' }).click()
  await expect(card).toContainText('Rotated. The old token is refused from now on; the snippets show the new one.')

  // Every snippet shows the new token, and the new one is the one the shell holds now.
  const after = await snippetsOf(card)
  const fresh = (await world.rpc<{ token: string }>('ui_tools.token')).token
  expect(fresh === token, 'the token changed').toBe(false)
  for (const { kind } of SNIPPETS) {
    expect(after[kind].token === fresh, `${kind} shows the new token`).toBe(true)
    expect(after[kind].url, kind).toBe(before[kind].url)
    await use(kind, after[kind])
    await refused(kind, before[kind])
  }

  // The token is in no log of the world, in either form.
  expect(world.logs()).not.toContain(token)
  expect(world.logs()).not.toContain(fresh)
})

test('a client name that is markup is shown as text, capped, and marked unverified', async ({
  startWorld,
  openPage,
}) => {
  const { world, card } = await ready(startWorld, openPage)
  const { token } = await world.rpc<{ token: string }>('ui_tools.token')
  const url = `http://127.0.0.1:${await world.uiToolsPort()}/mcp`
  const hostile = `<img src=x onerror="document.title='owned'">${'x'.repeat(200)}`
  const answer = await post('claude', { url, token }, 'initialize', {
    protocolVersion: '2025-03-26',
    capabilities: {},
    clientInfo: { name: hostile, version: '1' },
  })
  expect(answer.status).toBe(200)
  await expect(card.getByRole('row').filter({ hasText: '<img src=x' })).toContainText('unverified', { timeout: WITHIN })
  await expect(card.locator('img')).toHaveCount(0)
  const shown = (await card.getByRole('row').filter({ hasText: '<img src=x' }).locator('th').textContent()) ?? ''
  expect(shown.length).toBeLessThan(80)
  expect(shown.startsWith('<img src=x')).toBe(true)
})

test('a call without the token is refused and is not the last call', async ({ startWorld, openPage }) => {
  const { world, card } = await ready(startWorld, openPage)
  const url = `http://127.0.0.1:${await world.uiToolsPort()}/mcp`
  const answer = await post('claude', { url, token: 'not-the-token' }, 'tools/list', {})
  expect(answer.status).toBe(401)
  await expect(card).toContainText('No call yet')
  await expect(card).toContainText('No client has called yet.')
})
