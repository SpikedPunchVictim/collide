// The lens on the Tasks page, Save snapshot and Snapshots in Chrome over a fake owner (ts-0204-ea): a column for each
// group with its reason, "Not grouped" dimmed or gone, the stamp, a task that changes and stays in its group, a group
// chosen whole with nothing launched, Save snapshot on the chip, and the Snapshots of the view menu. The test plays
// the daemon's side: it sends the agent's tool calls. The same through a real daemon and a restart is
// `bridge-lens.spec.ts`.
// Two of the spike's "lens on the Tasks page" tests (sp-0009-bb, `test/agent-ui.test.tsx`) are ported here: every group
// and its reason show on the board and in the chip, and Save snapshot keeps the groups under a name, and Undo of the
// lens removes the lens board.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

const askButton = (page: Page) => page.getByRole('button', { name: /^(Ask|Asking…)/ }).first()
const box = (page: Page) => page.getByRole('dialog', { name: 'Ask an agent' })
const chip = (page: Page) => page.getByRole('region', { name: 'What the ask changed' })
const lens = (page: Page) => page.getByRole('region', { name: 'Lens', exact: true })
const group = (page: Page, name: string) => lens(page).getByRole('region', { name, exact: true })
const views = (page: Page) => page.getByRole('dialog', { name: 'Views' })
const viewMenu = (page: Page) => page.getByTitle('The view of this board')

const FINISHED = { end: { type: 'finished' }, cost: { type: 'not_reported' }, quality: 'unreported' }
const GROUPS = [
  { name: 'Parser', ids: ['plan:ts-0001-aa', 'plan:ts-0002-bb'], reason: 'both change the parser' },
  { name: 'Shell', ids: ['plan:ts-0003-cc'], reason: 'it draws the shell' },
]

let requests = 0

async function ask(page: Page, request: string): Promise<string> {
  const before = await page.evaluate(() => window.collideFake.callsTo('ask.start').length)
  await askButton(page).click()
  await box(page).getByLabel('Ask', { exact: true }).fill(request)
  await box(page).getByRole('button', { name: 'Ask the agent', exact: true }).click()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('ask.start').length)).toBe(before + 1)
  return page.evaluate(() => (window.collideFake.callsTo('ask.start').at(-1) as { ask: string }).ask)
}

async function callTool(page: Page, caller: string, name: string, args: unknown) {
  requests += 1
  const before = await page.evaluate(() => window.collideFake.callsTo('ui_tools.reply').length)
  const params = {
    requestId: `r${requests}`,
    caller,
    deadline: Date.now() + 60_000,
    message: { jsonrpc: '2.0', id: requests, method: 'tools/call', params: { name, arguments: args } },
  }
  await page.evaluate((each) => window.collideFake.push('ui_tools.request', each), params)
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('ui_tools.reply').length)).toBe(before + 1)
}

const end = (page: Page, id: string) =>
  page.evaluate((each) => window.collideFake.push('ask.outcome', each), { ask: id, outcome: FINISHED })

/** Opens the Tasks page, asks, and has the agent show `groups`. The chip is the one of that lens. */
async function lensed(page: Page, over: Record<string, unknown> = {}) {
  const id = await ask(page, 'group these')
  await callTool(page, id, 'show_groups', { surface: 'tasks', title: 'Same files', groups: GROUPS, ...over })
  await end(page, id)
  await expect(lens(page)).toBeVisible()
}

test('every group and its reason show on the board and in the chip, with the stamp (S6)', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await lensed(page)
  for (const each of GROUPS) {
    await expect(group(page, each.name)).toContainText(each.reason)
    await expect(chip(page).getByRole('list', { name: 'Groups of the lens' })).toContainText(each.reason)
  }
  await expect(group(page, 'Parser')).toContainText('Write the parser')
  await expect(lens(page).getByRole('status', { name: 'About this lens' })).toContainText('claude-haiku (haiku)')
  await expect(lens(page).getByRole('status', { name: 'About this lens' })).toContainText('does not follow the tasks')
})

test('"Not grouped" is dimmed when the rest is dim, and is not there when the rest is hidden', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await lensed(page, { rest: 'dim' })
  const rest = lens(page).getByRole('region', { name: 'Not grouped', exact: true })
  await expect(rest).toHaveAttribute('data-rest', 'dim')
  await expect(rest).toContainText('The agent left these out')
  await chip(page).getByRole('button', { name: 'Close the lens' }).click()
  await expect(lens(page)).toHaveCount(0)
  await lensed(page, { rest: 'hide' })
  await expect(group(page, 'Parser')).toBeVisible()
  await expect(page.getByRole('region', { name: 'Not grouped' })).toHaveCount(0)
})

test('a task that changes stays in its group and shows its state now', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await lensed(page)
  const over = { title: 'Write the parser, again', state: { category: 'done', status: 'done' } }
  await page.evaluate((each) => window.collideFake.edit('plan:ts-0001-aa', each), over)
  await page.evaluate(() => window.collideFake.announce('plan'))
  await expect(group(page, 'Parser')).toContainText('Write the parser, again')
  await expect(group(page, 'Parser')).toContainText('done')
  await expect(group(page, 'Shell')).not.toContainText('Write the parser')
})

test('a group is chosen whole, and nothing is launched', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await lensed(page)
  await group(page, 'Parser').getByRole('button', { name: 'Select group' }).click()
  const chosen = group(page, 'Parser').getByRole('button', { name: 'Group selected' })
  await expect(chosen).toHaveAttribute('aria-pressed', 'true')
  await expect(group(page, 'Parser')).toContainText('2 selected')
  await expect(group(page, 'Shell')).not.toContainText('selected')
  expect(await page.evaluate(() => window.collideFake.callsTo('run.start'))).toEqual([])
  await group(page, 'Parser').getByRole('button', { name: 'Group selected' }).click()
  await expect(group(page, 'Parser')).not.toContainText('selected')
})

test('a lens never offers Save as a view, and Close the lens removes it with its chip', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await lensed(page)
  await expect(chip(page).getByRole('button', { name: 'Save as a view…' })).toHaveCount(0)
  await chip(page).getByRole('button', { name: 'Close the lens' }).click()
  await expect(lens(page)).toHaveCount(0)
  await expect(chip(page)).toHaveCount(0)
})

test('Save snapshot keeps the groups under a name, and Undo of the lens removes the lens board (S6)', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask')
  await lensed(page)
  await chip(page).getByRole('button', { name: 'Save snapshot…' }).click()
  const popover = page.getByRole('dialog', { name: 'Save this lens as a snapshot' })
  await expect(popover.getByLabel('Name')).toHaveValue('Same files')
  await popover.getByLabel('Name').fill('Parser groups')
  await popover.getByRole('button', { name: 'Save snapshot' }).click()
  await expect(chip(page)).toContainText('Saved as a snapshot: Parser groups')
  const saved = await page.evaluate(() => window.collideFake.callsTo('task.save_snapshot'))
  expect(saved).toHaveLength(1)
  expect(saved[0]).toMatchObject({
    name: 'Parser groups',
    lens: { title: 'Same files', rest: 'dim', groups: [{ name: 'Parser' }, { name: 'Shell' }] },
  })
  expect(await page.evaluate(() => window.collideFake.callsTo('task.save_view'))).toEqual([])

  await chip(page).getByRole('button', { name: 'Undo the view' }).click()
  await expect(lens(page)).toHaveCount(0)
  await viewMenu(page).click()
  await expect(views(page)).toContainText('Snapshots, yours')
  await expect(views(page)).toContainText('Parser groups')
  await expect(views(page)).toContainText('a lens · saved')
  await expect(views(page)).toContainText('claude-haiku (haiku)')
})

test('a name that is not a file name is refused in plain words, and nothing is saved', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await lensed(page)
  await chip(page).getByRole('button', { name: 'Save snapshot…' }).click()
  const popover = page.getByRole('dialog', { name: 'Save this lens as a snapshot' })
  await popover.getByLabel('Name').fill('a/b')
  await expect(popover).toContainText('has a `/`')
  await expect(popover.getByRole('button', { name: 'Save snapshot' })).toBeDisabled()
  expect(await page.evaluate(() => window.collideFake.callsTo('task.save_snapshot'))).toEqual([])
})

test('opening a snapshot draws its lens again, marked with its time, with no Undo; it can be deleted', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask')
  await lensed(page)
  await chip(page).getByRole('button', { name: 'Save snapshot…' }).click()
  const popover = page.getByRole('dialog', { name: 'Save this lens as a snapshot' })
  await popover.getByRole('button', { name: 'Save snapshot' }).click()
  await expect(chip(page)).toContainText('Saved as a snapshot: Same files')
  await chip(page).getByRole('button', { name: 'Close the lens' }).click()
  await expect(lens(page)).toHaveCount(0)

  await viewMenu(page).click()
  await views(page).getByRole('button', { name: /^Same files/ }).click()
  await expect(group(page, 'Parser')).toContainText('both change the parser')
  await expect(group(page, 'Shell')).toContainText('it draws the shell')
  await expect(chip(page)).toContainText('Snapshot “Same files”, saved at')
  await expect(chip(page)).toContainText('It does not follow the tasks')
  await expect(chip(page).getByRole('button', { name: 'Undo the view' })).toHaveCount(0)
  await expect(chip(page).getByRole('button', { name: 'Save snapshot…' })).toHaveCount(0)

  await viewMenu(page).click()
  await views(page).getByRole('button', { name: 'Delete the snapshot Same files' }).click()
  await views(page).getByRole('button', { name: 'Yes, delete Same files' }).click()
  await expect(views(page)).not.toContainText('Snapshots, yours')
  expect(await page.evaluate(() => window.collideFake.callsTo('task.delete_snapshot'))).toHaveLength(1)
})

test('the controls of the other chips: Keep for a view and Clear the marks for marked tasks', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  const id = await ask(page, 'ready first')
  await callTool(page, id, 'set_view', { surface: 'tasks', title: 'Ready', filter: { status: ['ready'] } })
  await end(page, id)
  await chip(page).getByRole('button', { name: 'Keep the view' }).click()
  await expect(chip(page)).toHaveCount(0)
  await callTool(page, id, 'highlight', { surface: 'tasks', ids: ['plan:ts-0001-aa'], title: 'Start here' })
  await chip(page).getByRole('button', { name: 'Clear the marks' }).click()
  await expect(chip(page)).toHaveCount(0)
  await expect(page.locator('[data-marked="true"]')).toHaveCount(0)
})
