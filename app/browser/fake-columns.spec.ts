// The Field by epic, label or source in Chrome over a fake owner (ts-0303-hd): the agent's `set_view` with each mode,
// a saved view of each, a task with two labels drawn in both columns, the copy dashed, one selection across both,
// the arrow keys, and a filter that empties a column. The test plays the daemon's side: it sends the tool call. The
// page plays the world `field-columns` (`test/support/field-world.ts`).
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

const column = (page: Page, name: string) => page.getByRole('region', { name, exact: true })
const card = (page: Page, title: string) => page.locator('[data-card]', { hasText: title })
const columnNames = (page: Page) =>
  page.locator('section[data-column]').evaluateAll((each) => each.map((one) => one.getAttribute('aria-label')))
const askButton = (page: Page) => page.getByRole('button', { name: /^(Ask|Asking…)/ }).first()
const box = (page: Page) => page.getByRole('dialog', { name: 'Ask an agent' })

const FINISHED = { end: { type: 'finished' }, cost: { type: 'not_reported' }, quality: 'unreported' }

let requests = 0

async function ask(page: Page, request: string): Promise<string> {
  const before = await page.evaluate(() => window.collideFake.callsTo('ask.start').length)
  await askButton(page).click()
  await box(page).getByLabel('Ask', { exact: true }).fill(request)
  await box(page).getByRole('button', { name: 'Ask', exact: true }).click()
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

/** The agent groups the Field by a mode. */
async function groupBy(page: Page, mode: string) {
  const id = await ask(page, `group by ${mode}`)
  await callTool(page, id, 'set_view', { surface: 'field', title: `By ${mode}`, group_by: mode })
  await page.evaluate((each) => window.collideFake.push('ask.outcome', each), { ask: id, outcome: FINISHED })
  await expect(box(page)).toHaveCount(0)
}

/** The place of the card that has the focus: its column's name, and its title. */
const focused = (page: Page) =>
  page.evaluate(() => {
    const on = document.activeElement
    return {
      column: on?.closest('section[data-column]')?.getAttribute('aria-label') ?? null,
      title: on?.querySelector('span')?.textContent ?? null,
    }
  })

test('the agent groups the Field by epic, label and source, and the columns are named by them', async ({
  openFake,
}) => {
  const page = await openFake('field-columns')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await groupBy(page, 'epic')
  await expect.poll(() => columnNames(page)).toEqual(['The drawer', 'The Field', 'No epic'])
  await groupBy(page, 'label')
  await expect.poll(() => columnNames(page)).toEqual(['a11y', 'perf', 'ux', 'No label'])
  await groupBy(page, 'source')
  await expect.poll(() => columnNames(page)).toEqual(['plan', 'eight'])
})

test('a saved view of each mode is drawn by it, and each says what its columns hold', async ({ openFake }) => {
  const page = await openFake('field-columns')
  const expected = {
    'by-epic': ['The drawer', 'The Field', 'No epic'],
    'by-label': ['a11y', 'perf', 'ux', 'No label'],
    'by-source': ['plan', 'eight'],
  }
  for (const [view, names] of Object.entries(expected)) {
    await page.getByTitle('The view of this board').click()
    await page.getByRole('dialog', { name: 'Views' }).getByRole('button', { name: new RegExp(`^${view}`) }).click()
    await expect.poll(() => columnNames(page)).toEqual(names)
  }
  await expect(column(page, 'plan')).toContainText('4 open')
})

test('a view of one epic that asks for epic columns is drawn as Auto, with nothing said', async ({ openFake }) => {
  const page = await openFake('field-columns')
  await page.getByTitle('The view of this board').click()
  await page.getByRole('dialog', { name: 'Views' }).getByRole('button', { name: /^one-epic/ }).click()
  await expect(card(page, 'Plan the drawer')).toBeVisible()
  await expect(column(page, 'The drawer')).toHaveCount(0)
  await expect.poll(() => columnNames(page)).toEqual(['Ready', 'Active', 'Review'])
})

test('a task with two labels is in both columns, the copy dashed, and a click selects both', async ({ openFake }) => {
  const page = await openFake('field-columns')
  await groupBy(page, 'label')
  const design = card(page, 'Design the board')
  await expect(design).toHaveCount(2)
  const home = column(page, 'perf').locator('[data-card]', { hasText: 'Design the board' })
  const copy = column(page, 'ux').locator('[data-card]', { hasText: 'Design the board' })
  await expect(home).toContainText('Also: ux')
  await expect(copy).toContainText('Also under perf')
  await expect(copy).toHaveAttribute('data-copy', 'true')
  await expect(home).not.toHaveAttribute('data-copy', 'true')
  await copy.click()
  await expect(home).toHaveAttribute('aria-current', 'true')
  await expect(copy).toHaveAttribute('aria-current', 'true')
  await expect(page.getByRole('complementary').first()).toBeVisible()
})

test('the arrow keys visit each copy of a two-label task once, each in its own column', async ({ openFake }) => {
  const page = await openFake('field-columns')
  await groupBy(page, 'label')
  await column(page, 'perf').locator('[data-card]').first().focus()
  const perf = [await focused(page)]
  for (let step = 0; step < 2; step += 1) {
    await page.keyboard.press('ArrowDown')
    perf.push(await focused(page))
  }
  expect(perf.map((each) => each.title)).toEqual(['Write the parser', 'Design the board', 'Ship the shell'])
  await column(page, 'ux').locator('[data-card]').first().focus()
  const ux = [await focused(page)]
  for (let step = 0; step < 2; step += 1) {
    await page.keyboard.press('ArrowDown')
    ux.push(await focused(page))
  }
  expect(ux.map((each) => each.title)).toEqual(['Design the board', 'Build the Field', 'Parse the old notes'])
  expect(ux.every((each) => each.column === 'ux')).toBe(true)
})

test('a filter that empties a column leaves it, and it says Nothing here', async ({ openFake }) => {
  const page = await openFake('field-columns')
  const id = await ask(page, 'the a11y ones, by epic')
  await callTool(page, id, 'set_view', {
    surface: 'field',
    title: 'a11y by epic',
    group_by: 'epic',
    filter: { label: ['a11y'] },
  })
  await expect(card(page, 'Parse the old notes')).toBeVisible()
  await expect.poll(() => columnNames(page)).toEqual(['The drawer', 'The Field', 'No epic'])
  await expect(column(page, 'The Field')).toContainText('Nothing here')
  await expect(column(page, 'The drawer')).toContainText('Nothing here')
})
