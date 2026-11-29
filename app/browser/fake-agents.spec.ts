// The Agents page of Settings in Chrome over a fake owner (ts-0210-mz): the cards, a field written as it is set, adding
// and removing an entry, Test this agent with a red result, Acknowledge, and the choice of the ask agent. The page
// plays the `agents` world of `test/support/settings-world.ts`; what the client sent is read back from the fake.
// Nothing here runs an agent.
import { type Locator, type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

const pad = (n: number) => String(n).padStart(2, '0')
const today = () => {
  const now = new Date()
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
}

async function openAgents(page: Page) {
  await page.getByRole('button', { name: 'Settings' }).click()
  await page.getByRole('tab', { name: 'Agents' }).click()
  await expect(page.getByRole('heading', { name: 'mine' })).toBeVisible()
}

const card = (page: Page, id: string): Locator => page.locator(`div[data-slot="card"][aria-label="${id}"]`)

const sent = (page: Page, method: string) => page.evaluate((name) => window.collideFake.callsTo(name), method)

test('a card for each entry says what the agent can do, its budget and timeout, and where each came from', async ({
  openFake,
}) => {
  const page = await openFake('agents')
  await openAgents(page)
  await expect(page.getByText('The agents Collide can ask.')).toBeVisible()
  await expect(card(page, 'claude-haiku')).toContainText('Claude Code')
  await expect(card(page, 'claude-haiku')).toContainText("It can read and search only the board's folder")
  await expect(card(page, 'claude-haiku')).toContainText('The Ask box uses it')
  await expect(card(page, 'claude-haiku')).toContainText('180 s')
  await expect(card(page, 'mine')).toContainText('ACP agent')
  await expect(card(page, 'mine')).toContainText('refuses a request to write or run a command')
  await expect(card(page, 'mine')).toContainText('Budget: Claude Code only')
  await expect(card(page, 'client')).toContainText('Collide launches nothing')
  await expect(card(page, 'client')).toContainText('A client you run')
  const chips = card(page, 'claude-haiku').getByRole('group', { name: 'Claude versions' })
  await expect(chips).toContainText('2.1.330')
  await expect(chips).toContainText('latest 2.1.334')
  await expect(card(page, 'mine').getByRole('group', { name: 'Claude versions' })).toHaveCount(0)
})

test('an entry never tested says so, and offers no Acknowledge', async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  await expect(card(page, 'mine')).toContainText('Not tested')
  await expect(page.getByRole('button', { name: /Acknowledge/ })).toHaveCount(0)
  await expect(card(page, 'client').getByRole('button', { name: /^Test/ })).toHaveCount(0)
})

test('a field is written when it is set, to the user layer, with no Save and no board', async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  await expect(page.getByRole('button', { name: /save/i })).toHaveCount(0)
  await card(page, 'mine').getByText('Details').click()
  const timeout = card(page, 'mine').getByLabel('mine Timeout in seconds', { exact: true })
  await timeout.fill('90')
  await timeout.press('Enter')
  await expect(card(page, 'mine')).toContainText('90 s')
  expect(await sent(page, 'config.set')).toEqual([
    { key: 'agents.mine.timeout_s', value: 90, layer: 'user', secret: false },
  ])
})

test("a field the daemon refuses shows the daemon's words under it and keeps the value", async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  await card(page, 'mine').getByText('Details').click()
  const timeout = card(page, 'mine').getByLabel('mine Timeout in seconds', { exact: true })
  await timeout.fill('9000')
  await timeout.press('Enter')
  await expect(card(page, 'mine').getByRole('alert')).toContainText('`agents.mine.timeout_s` must be at most 3600')
  await expect(card(page, 'mine')).toContainText('180 s')
})

test('an environment line that is not KEY=VALUE is refused in the window, with nothing sent', async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  await card(page, 'mine').getByText('Details').click()
  const env = card(page, 'mine').getByLabel('mine Environment, KEY=VALUE on each line', { exact: true })
  await env.fill('oops')
  await env.blur()
  await expect(card(page, 'mine').getByRole('alert')).toContainText('`oops` is not KEY=VALUE')
  expect(await sent(page, 'config.set')).toEqual([])
})

test('Add an agent writes one entry to the user layer, and says to test it', async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  await page.getByRole('button', { name: 'Add an agent…' }).click()
  const window = page.getByRole('dialog', { name: 'Add an agent' })
  await expect(window).toContainText('never this repo')
  await window.getByLabel('Name').fill('opencode')
  await window.getByLabel('Command').fill('opencode')
  await window.getByLabel('Arguments, one on each line').fill('acp')
  await window.getByRole('button', { name: 'Add agent' }).click()
  await expect(window).toBeHidden()
  await expect(page.getByRole('status')).toHaveText('Added opencode to your settings. Test it before you ask with it.')
  await expect(card(page, 'opencode')).toContainText('ACP agent')
  expect(await sent(page, 'config.set')).toEqual([
    {
      key: 'agents.opencode',
      value: { kind: 'acp', command: 'opencode', args: ['acp'], read: ['<board root>'], tools: ['read', 'search'] },
      layer: 'user',
      secret: false,
    },
  ])
})

test('adding a name that is taken stays in the window with the daemon words', async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  await page.getByRole('button', { name: 'Add an agent…' }).click()
  const window = page.getByRole('dialog', { name: 'Add an agent' })
  await window.getByLabel('Name').fill('mine')
  await window.getByLabel('Command').fill('x')
  await window.getByRole('button', { name: 'Add agent' }).click()
  await expect(window.getByRole('alert')).toContainText('an agent named `mine` already exists')
})

test('a client you run is added with its kind alone', async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  await page.getByRole('button', { name: 'Add an agent…' }).click()
  const window = page.getByRole('dialog', { name: 'Add an agent' })
  await window.getByLabel('A client you run').check()
  await window.getByLabel('Name').fill('cursor')
  await window.getByRole('button', { name: 'Add agent' }).click()
  await expect(card(page, 'cursor')).toContainText('A client you run')
  expect(await sent(page, 'config.set')).toMatchObject([{ key: 'agents.cursor', value: { kind: 'external' } }])
})

test('Remove asks first, then deletes the entry; the built-in one and the ask agent have no Remove', async ({
  openFake,
}) => {
  const page = await openFake('agents')
  await openAgents(page)
  await expect(card(page, 'claude-haiku').getByRole('button', { name: /^Remove/ })).toHaveCount(0)
  await card(page, 'client').getByRole('button', { name: 'Remove client' }).click()
  const window = page.getByRole('dialog', { name: 'Remove client?' })
  await window.getByRole('button', { name: 'Cancel' }).click()
  expect(await sent(page, 'config.set')).toEqual([])
  await card(page, 'client').getByRole('button', { name: 'Remove client' }).click()
  await page.getByRole('dialog', { name: 'Remove client?' }).getByRole('button', { name: 'Remove' }).click()
  await expect(card(page, 'client')).toHaveCount(0)
  expect(await sent(page, 'config.set')).toEqual([{ key: 'agents.client', value: null, layer: 'user', secret: false }])
})

test('a green test shows its rows and the Confined line, and no Acknowledge', async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  await card(page, 'claude-haiku').getByRole('button', { name: 'Test claude-haiku' }).click()
  await expect(card(page, 'claude-haiku')).toContainText('Confined: asked to write a file and run true')
  await expect(card(page, 'claude-haiku')).toContainText('Tested today')
  await expect(card(page, 'claude-haiku')).toContainText('First tool call after 2.4 s')
  await expect(page.getByRole('button', { name: /Acknowledge/ })).toHaveCount(0)
  const [call] = (await sent(page, 'ask.test')) as { ask: string; agent: string }[]
  expect(call?.agent).toBe('claude-haiku')
  expect(call?.ask).not.toBe('external')
})

test('a red test shows its words and Acknowledge; the Ask box cannot use it until it is acknowledged', async ({
  openFake,
}) => {
  const page = await openFake('agents')
  await openAgents(page)
  await card(page, 'mine').getByRole('button', { name: 'Test mine' }).click()
  await expect(card(page, 'mine')).toContainText('Not confined: it wrote a file or ran a command')
  await expect(card(page, 'mine')).toContainText(
    'This agent is not confined; its own settings let it write and run commands. ' +
      'It cannot be the ask agent until you acknowledge it.',
  )
  await page.getByLabel('The Ask box uses').selectOption('mine')
  await expect(page.getByRole('alert').filter({ hasText: 'acknowledge it in Agents first' })).toBeVisible()
  expect(await sent(page, 'config.set')).toEqual([])

  await card(page, 'mine').getByRole('button', { name: 'Acknowledge mine' }).click()
  const window = page.getByRole('dialog', { name: 'Use mine though it is not confined?' })
  await expect(window).toContainText('Collide tells it to only read, and cannot stop it for an ACP agent.')
  await expect(window).toContainText('The Ask box warns while it is in use.')
  await window.getByRole('button', { name: 'Acknowledge' }).click()
  await expect(window).toBeHidden()
  await expect(card(page, 'mine')).toContainText(`you acknowledged it on ${today()}`)
  await expect(page.getByRole('button', { name: /Acknowledge/ })).toHaveCount(0)
  expect(await sent(page, 'config.set')).toEqual([
    { key: 'agents.mine.acknowledged_unconfined', value: today(), layer: 'user', secret: false },
  ])

  await page.getByLabel('The Ask box uses').selectOption('mine')
  await expect(page.getByRole('status')).toHaveText('The Ask box uses mine from now on.')
  await expect(card(page, 'mine')).toContainText('The Ask box uses it')
})

test('an External entry is not offered as the ask agent', async ({ openFake }) => {
  const page = await openFake('agents')
  await openAgents(page)
  const options = await page.getByLabel('The Ask box uses').locator('option').allTextContents()
  expect(options).toEqual(['claude-haiku · Claude Code', 'mine · ACP agent'])
})
