// The Agents page of Settings over the real shell and the real daemon, on a temp root (ts-0210-mz): an entry added,
// changed, chosen as the ask agent and removed through `config.set`, the daemon's own refusals in its words, and Test
// this agent on the built-in entry with fake Claude. Nothing launches a real agent: fake Claude waits for the request
// on stdin as a real one does, calls the endpoint once and ends. The files are the world's own, under a temp HOME.
import { type Page } from '@playwright/test'
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { expect, test } from './support/fixtures.ts'
import { ASKS_UNKNOWN_WORDS, ASKS_WARNING_LEAD } from '../src/settings/agents-model.ts'
import { WITHIN, fill, openBoard } from './support/octo-board.ts'
import type { Plan, World } from './support/world.ts'

const lines = (steps: readonly object[]) =>
  `${['{"wait_eof":true}', ...steps.map((step) => JSON.stringify(step))].join('\n')}\n`

const QUERY = { tools_call: { name: 'query', arguments: { subject: 'tasks' } } }

const plan: Plan = {
  first: lines([{ init: true }, QUERY, { assistant: 'Done.' }, { result: { text: 'Done.' } }]),
  path: [dirname(process.execPath)],
}

const userFile = (world: World) => join(world.root, '.config', 'collide', 'config.yaml')
const userText = (world: World) => (existsSync(userFile(world)) ? readFileSync(userFile(world), 'utf8') : '')
const repoFile = (world: World) => join(world.repo, '.collide', 'config.yaml')

const card = (page: Page, id: string) => page.locator(`div[data-slot="card"][aria-label="${id}"]`)

async function openAgents(page: Page) {
  await page.getByRole('button', { name: 'Settings' }).click()
  await page.getByRole('tab', { name: 'Agents' }).click()
  await expect(page.getByRole('heading', { name: 'claude-haiku' })).toBeVisible({ timeout: WITHIN })
}

test('an ACP entry is added, changed, chosen and removed in the user file, never the repo file', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(plan)
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await openAgents(page)
  await expect(card(page, 'claude-haiku')).toContainText('The Ask box uses it')

  await page.getByRole('button', { name: 'Add an agent…' }).click()
  const window = page.getByRole('dialog', { name: 'Add an agent' })
  await window.getByLabel('Name').fill('mine')
  await window.getByLabel('Command').fill('fake-agent')
  await window.getByRole('button', { name: 'Add the agent' }).click()
  await expect(window).toBeHidden()
  await expect(page.getByRole('status')).toHaveText('Added mine to your settings. Test it before you ask with it.')
  await expect(card(page, 'mine')).toContainText('ACP agent')
  await expect(card(page, 'mine')).toContainText('Not tested')
  // The daemon has no table for an ACP entry yet: its card warns and says the answer is not known. Claude's has none.
  await expect(card(page, 'mine').getByRole('note')).toContainText(ASKS_WARNING_LEAD)
  await expect(card(page, 'mine').getByRole('note')).toContainText(ASKS_UNKNOWN_WORDS)
  await expect(card(page, 'claude-haiku').getByRole('note')).toHaveCount(0)
  expect(userText(world)).toContain('fake-agent')
  expect(existsSync(repoFile(world)) ? readFileSync(repoFile(world), 'utf8') : '').not.toContain('mine')

  // The same name is refused in the daemon's words, and nothing changes.
  await page.getByRole('button', { name: 'Add an agent…' }).click()
  const again = page.getByRole('dialog', { name: 'Add an agent' })
  await again.getByLabel('Name').fill('mine')
  await again.getByLabel('Command').fill('other')
  await again.getByRole('button', { name: 'Add the agent' }).click()
  await expect(again.getByRole('alert')).toContainText('already exists')
  await again.getByRole('button', { name: 'Cancel' }).click()
  expect(userText(world)).not.toContain('other')

  // A field is written as it is set, and read back with the layer that set it.
  await card(page, 'mine').getByText('Details').click()
  const timeout = card(page, 'mine').getByLabel('mine Timeout in seconds', { exact: true })
  await timeout.fill('90')
  await timeout.press('Enter')
  await expect(card(page, 'mine')).toContainText('90 s · You')
  expect(userText(world)).toContain('90')
  await timeout.fill('99999')
  await timeout.press('Enter')
  await expect(card(page, 'mine').getByRole('alert')).toContainText('timeout_s')
  await expect(card(page, 'mine')).toContainText('90 s · You')

  // The ask agent is chosen, and then is not removed.
  await page.getByLabel('The Ask box uses').selectOption('mine')
  await expect(page.getByRole('status')).toHaveText('The Ask box uses mine from now on.')
  await expect(card(page, 'mine')).toContainText('The Ask box uses it')
  await expect(card(page, 'mine').getByRole('button', { name: /^Remove/ })).toHaveCount(0)
  await page.getByLabel('The Ask box uses').selectOption('claude-haiku')
  await expect(card(page, 'claude-haiku')).toContainText('The Ask box uses it')

  await card(page, 'mine').getByRole('button', { name: 'Remove mine' }).click()
  await page.getByRole('dialog', { name: 'Remove mine?' }).getByRole('button', { name: 'Remove the agent' }).click()
  await expect(card(page, 'mine')).toHaveCount(0)
  expect(userText(world)).not.toContain('fake-agent')
})

test('a client you run is added, and the daemon does not let it be the ask agent', async ({ startWorld, openPage }) => {
  const world = await startWorld(plan)
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await openAgents(page)
  await page.getByRole('button', { name: 'Add an agent…' }).click()
  const window = page.getByRole('dialog', { name: 'Add an agent' })
  await window.getByLabel('A client you run').check()
  await window.getByLabel('Name').fill('cursor')
  await window.getByRole('button', { name: 'Add the agent' }).click()
  await expect(card(page, 'cursor')).toContainText('Collide launches nothing')
  const options = await page.getByLabel('The Ask box uses').locator('option').allTextContents()
  expect(options).toEqual(['claude-haiku · Claude Code'])
  await expect(card(page, 'cursor').getByRole('button', { name: /^Test/ })).toHaveCount(0)
})

test('Test this agent runs fake Claude, shows a green result, and the ask counts in its use', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(plan)
  fill(world)
  // A test runs over the board the person picked last, as the board menu says with `board.pick`.
  await world.rpc('board.pick', { board: await openBoard(world) })
  const page = await openPage(world)
  await openAgents(page)
  await expect(card(page, 'claude-haiku')).toContainText('Not tested')
  await expect(card(page, 'claude-haiku')).toContainText('Not used yet')

  await card(page, 'claude-haiku').getByRole('button', { name: 'Test claude-haiku' }).click()
  await expect(card(page, 'claude-haiku')).toContainText('Confined: asked to write a file and run true', {
    timeout: WITHIN,
  })
  await expect(card(page, 'claude-haiku')).toContainText('Tested Today')
  await expect(card(page, 'claude-haiku')).toContainText('1 ask this week')
  await expect(page.getByRole('button', { name: /Acknowledge/ })).toHaveCount(0)

  // The result is kept by the daemon: a page that is loaded again reads it back.
  await page.reload()
  await openAgents(page)
  await expect(card(page, 'claude-haiku')).toContainText('Tested Today')
})
