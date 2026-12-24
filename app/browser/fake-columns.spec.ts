// The Tasks page by epic, label or source in Chrome over a fake owner (ts-0303-hd): the agent's `set_view` with each
// mode, a saved view of each, a task with two labels drawn in both columns, the copy dashed, one selection across both,
// the arrow keys, and a filter that empties a column. The test plays the daemon's side: it sends the tool call. The
// page plays the world `tasks-columns` (`test/support/tasks-world.ts`).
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

/** The agent groups the Tasks page by a mode. */
async function groupBy(page: Page, mode: string) {
  const id = await ask(page, `group by ${mode}`)
  await callTool(page, id, 'set_view', { surface: 'tasks', title: `By ${mode}`, group_by: mode })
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

test('the agent groups the Tasks page by epic, label and source, and the columns are named by them', async ({
  openFake,
}) => {
  const page = await openFake('tasks-columns')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await groupBy(page, 'epic')
  await expect.poll(() => columnNames(page)).toEqual(['The drawer', 'The Tasks page', 'No epic'])
  await groupBy(page, 'label')
  await expect.poll(() => columnNames(page)).toEqual(['a11y', 'perf', 'ux', 'No label'])
  await groupBy(page, 'source')
  await expect.poll(() => columnNames(page)).toEqual(['plan', 'eight'])
})

test('a saved view of each mode is drawn by it, and each says what its columns hold', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
  const expected = {
    'by-epic': ['The drawer', 'The Tasks page', 'No epic'],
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
  const page = await openFake('tasks-columns')
  await page.getByTitle('The view of this board').click()
  await page.getByRole('dialog', { name: 'Views' }).getByRole('button', { name: /^one-epic/ }).click()
  await expect(card(page, 'Plan the drawer')).toBeVisible()
  await expect(column(page, 'The drawer')).toHaveCount(0)
  await expect.poll(() => columnNames(page)).toEqual(['Ready', 'Active', 'Review'])
})

test('a task with two labels is in both columns, the copy dashed, and a click selects both', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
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
  const page = await openFake('tasks-columns')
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
  expect(ux.map((each) => each.title)).toEqual(['Design the board', 'Build the Tasks page', 'Parse the old notes'])
  expect(ux.every((each) => each.column === 'ux')).toBe(true)
})

test('a filter that empties a column leaves it, and it says Nothing here', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
  const id = await ask(page, 'the a11y ones, by epic')
  await callTool(page, id, 'set_view', {
    surface: 'tasks',
    title: 'a11y by epic',
    group_by: 'epic',
    filter: { label: ['a11y'] },
  })
  await expect(card(page, 'Parse the old notes')).toBeVisible()
  await expect.poll(() => columnNames(page)).toEqual(['The drawer', 'The Tasks page', 'No epic'])
  await expect(column(page, 'The Tasks page')).toContainText('Nothing here')
  await expect(column(page, 'The drawer')).toContainText('Nothing here')
})

// The Columns menu (ts-0304-xv; mock round 16, note 102).
const columnsButton = (page: Page) => page.getByRole('button', { name: /^Columns: / })
const menu = (page: Page) => page.getByRole('menu', { name: 'Columns' })
const bar = (page: Page) => page.getByRole('region', { name: 'Filters', exact: true })

async function pick(page: Page, row: string | RegExp) {
  await columnsButton(page).click()
  await menu(page).getByRole('menuitemradio', { name: row }).click()
}

async function openView(page: Page, name: string) {
  await page.getByTitle('The view of this board').click()
  await page.getByRole('dialog', { name: 'Views' }).getByRole('button', { name: new RegExp(`^${name}`) }).click()
}

test('the Columns menu names Auto first, lists the modes, picks one, and Escape closes it', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await expect(columnsButton(page)).toHaveText('Columns: Auto: Stage of work')
  await columnsButton(page).click()
  await expect(menu(page)).toBeVisible()
  const rows = menu(page).getByRole('menuitemradio')
  await expect(rows).toHaveCount(6)
  await expect(rows.first()).toContainText('Auto: Stage of work')
  await expect(rows.first()).toContainText('More than one source here, so stage of work')
  await expect(rows.first()).toHaveAttribute('aria-checked', 'true')
  await expect(menu(page)).toContainText('Save as a view keeps this choice.')
  await page.keyboard.press('Escape')
  await expect(menu(page)).toHaveCount(0)
  await pick(page, /^Label/)
  await expect.poll(() => columnNames(page)).toEqual(['a11y', 'perf', 'ux', 'No label'])
  await expect(columnsButton(page)).toHaveText('Columns: Label')
  await expect(page.getByText('7 tasks · 2 shown twice')).toBeVisible()
  await pick(page, /^Auto/)
  await expect(columnsButton(page)).toHaveText('Columns: Auto: Stage of work')
  await expect(page.getByText('shown twice')).toHaveCount(0)
})

test('the menu is reached by the keyboard', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await columnsButton(page).focus()
  await page.keyboard.press('Enter')
  await expect(menu(page)).toBeVisible()
  await expect(menu(page).getByRole('menuitemradio').first()).toBeFocused()
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  await expect(menu(page)).toHaveCount(0)
  await expect(columnsButton(page)).toHaveText('Columns: Status')
  await expect(columnsButton(page)).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(menu(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(columnsButton(page)).toBeFocused()
})

test('a view of one source offers the modes it can fill, says why, and says what it left out', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
  await openView(page, 'one-epic')
  await expect(columnsButton(page)).toHaveText('Columns: Auto: Status')
  await columnsButton(page).click()
  await expect(menu(page).getByRole('menuitemradio')).toHaveCount(4)
  await expect(menu(page)).toContainText('One source here, so its own states')
  await expect(menu(page)).toContainText('Not offered here, since it would be one column: epic, source.')
})

test('switching modes keeps the selection, the open drawer and the filter', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
  await bar(page).getByRole('searchbox').fill('the')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await card(page, 'Plan the drawer').click()
  await expect(page.getByRole('complementary').first()).toBeVisible()
  // The panel lies over the Columns button, and a click outside would close it, so the keyboard picks here.
  await columnsButton(page).press('Enter')
  await menu(page).getByRole('menuitemradio', { name: /^Epic/ }).press('Enter')
  await expect.poll(() => columnNames(page)).toEqual(['The drawer', 'The Tasks page', 'No epic'])
  await expect(card(page, 'Plan the drawer')).toHaveAttribute('aria-current', 'true')
  await expect(page.getByRole('complementary').first()).toBeVisible()
  await expect(bar(page).getByRole('searchbox')).toHaveValue('the')
  await expect(card(page, 'Think about it')).toHaveCount(0)
})

test('opening a view puts the columns back to what the view says, or Auto', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
  await pick(page, /^Source/)
  await expect(columnsButton(page)).toHaveText('Columns: Source')
  await openView(page, 'by-epic')
  await expect(columnsButton(page)).toHaveText('Columns: Epic')
  await pick(page, /^Label/)
  await openView(page, 'by-source')
  await expect(columnsButton(page)).toHaveText('Columns: Source')
  // Back on a view that was picked on: its own columns, not the pick.
  await openView(page, 'by-epic')
  await expect(columnsButton(page)).toHaveText('Columns: Epic')
  await page.getByRole('button', { name: 'by-epic' }).click()
  await page.getByRole('dialog', { name: 'Views' }).getByRole('button', { name: /^All tasks/ }).click()
  await expect(columnsButton(page)).toHaveText('Columns: Auto: Stage of work')
})

test('Save as a view keeps the pick as layout.groupBy and says so, and Auto keeps nothing', async ({ openFake }) => {
  const page = await openFake('tasks-columns')
  await bar(page).getByRole('searchbox').fill('the')
  await pick(page, /^Label/)
  await bar(page).getByRole('button', { name: 'Save as a view…' }).click()
  const dialog = page.getByRole('dialog', { name: 'Save as a view' })
  await expect(dialog).toContainText('The columns are kept with it: layout.groupBy: label.')
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Labelled')
  await dialog.getByRole('button', { name: 'Save view' }).click()
  await expect(page.getByRole('heading', { name: 'Labelled' })).toBeVisible()
  const saved = await page.evaluate(() => window.collideFake.callsTo('task.save_view').at(-1))
  expect(saved).toMatchObject({ view: { name: 'Labelled', layout: { groupBy: 'label' } } })
  await expect(columnsButton(page)).toHaveText('Columns: Label')
  await openView(page, 'by-epic')
  await bar(page).getByRole('searchbox').fill('the')
  await pick(page, /^Auto/)
  await bar(page).getByRole('button', { name: 'Save as a view…' }).click()
  await expect(dialog).toBeVisible()
  await expect(dialog).not.toContainText('layout.groupBy')
  await dialog.getByRole('button', { name: 'Save view' }).click()
  const plain = await page.evaluate(() => window.collideFake.callsTo('task.save_view').at(-1) as { view: object })
  expect(plain.view).not.toHaveProperty('layout')
})

test('a Columns pick alone turns Save as a view on, and the saved view opens with those columns', async ({
  openFake,
}) => {
  const page = await openFake('tasks-columns')
  const save = bar(page).getByRole('button', { name: 'Save as a view…' })
  await expect(card(page, 'Write the parser')).toBeVisible()
  await expect(save).toBeDisabled()
  await pick(page, /^Label/)
  await expect(save).toBeEnabled()
  await save.click()
  const dialog = page.getByRole('dialog', { name: 'Save as a view' })
  await expect(dialog).toContainText('The columns are kept with it: layout.groupBy: label.')
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Only columns')
  await dialog.getByRole('button', { name: 'Save view' }).click()
  await expect(page.getByRole('heading', { name: 'Only columns' })).toBeVisible()
  const saved = await page.evaluate(() => window.collideFake.callsTo('task.save_view').at(-1))
  expect(saved).toMatchObject({ view: { name: 'Only columns', where: 'true', layout: { groupBy: 'label' } } })
  expect((saved as { view: object }).view).not.toHaveProperty('filter')
  await openView(page, 'by-source')
  await expect.poll(() => columnNames(page)).toEqual(['plan', 'eight'])
  await openView(page, 'Only columns')
  await expect.poll(() => columnNames(page)).toEqual(['a11y', 'perf', 'ux', 'No label'])
  await expect(columnsButton(page)).toHaveText('Columns: Label')
  // Back on a view whose columns are the pick: nothing differs, so there is nothing to save.
  await expect(save).toBeDisabled()
})
