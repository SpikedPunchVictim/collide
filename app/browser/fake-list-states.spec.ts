// The lists whose read fails and the lists with nothing in them, in Chrome over a fake owner (ts-0309-ga, ts-0310-dt,
// ts-0311-nv; note 106): an error is an alert with Collide's words and the daemon's reason, with Retry where the list
// can be read again from there; an empty list says what is missing and when it fills. The page makes a method fail
// (`collideFake.fail`, or `fail=` in the address for the first read).
import type { Locator, Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

const WHY = 'the daemon said no'

const fail = (page: Page, method: string, words: string | null = WHY) =>
  page.evaluate(([name, why]) => window.collideFake.fail(name!, why!), [method, words] as const)

const taskDrawer = (page: Page) => page.getByRole('complementary', { name: 'Task drawer' })
const card = (page: Page, title: string) => page.locator('[data-card]', { hasText: title })

/** The error of a list: an alert with Collide's words and the reason. */
async function failed(where: Page | Locator, words: string) {
  const alert = where.getByRole('alert').filter({ hasText: words })
  await expect(alert).toBeVisible()
  await expect(alert).toContainText(WHY)
  return alert
}

/** An empty list: what is missing and when it fills, and never an alert. */
async function empty(where: Page | Locator, title: string, hint: string) {
  const state = where.locator('[data-list-state="empty"]').filter({ hasText: title })
  await expect(state.first()).toBeVisible()
  await expect(state.first()).toContainText(hint)
  await expect(state.getByRole('alert')).toHaveCount(0)
}

async function settingsTab(page: Page, tab: string) {
  await page.getByRole('button', { name: 'Settings' }).click()
  await page.getByRole('tab', { name: tab }).click()
}

test('the board that cannot be read says so, and Retry reads it', async ({ openFake }) => {
  const page = await openFake('tasks-drawer&fail=task.list')
  const alert = await failed(page, 'The board could not be read.')
  await expect(page.locator('[data-card]')).toHaveCount(0)
  await fail(page, 'task.list', null)
  await alert.getByRole('button', { name: 'Retry' }).click()
  await expect(card(page, 'Design the board')).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
})

test('the plan that cannot be read says so, and Retry reads it', async ({ openFake }) => {
  const page = await openFake('planning&fail=task.list')
  await failed(page, 'The board could not be read.')
  await page.keyboard.press('4')
  const alert = await failed(page, 'The plan could not be read.')
  await fail(page, 'task.list', null)
  await alert.getByRole('button', { name: 'Retry' }).click()
  await expect(page.getByRole('heading', { name: 'Planning', level: 1 })).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
})

test('a plan with nothing in it says what is missing', async ({ openFake }) => {
  const page = await openFake('tasks-one-source')
  await expect(page.locator('[data-card]').first()).toBeVisible()
  await page.keyboard.press('4')
  await expect(page.getByRole('heading', { name: 'What do you want to build?' })).toBeVisible()
  await expect(page.locator('[data-plan]')).toHaveCount(0)
})

test('the drawer says when its task cannot be read', async ({ openFake }) => {
  const page = await openFake('tasks-drawer')
  await expect(card(page, 'Design the board')).toBeVisible()
  await fail(page, 'task.get')
  await card(page, 'Design the board').click()
  await failed(taskDrawer(page), 'The task could not be read.')
})

test('the changes of a task and the diff of a file say when they cannot be read', async ({ openFake }) => {
  const page = await openFake('tasks-changes')
  await card(page, 'Write the parser').click()
  await expect(taskDrawer(page).locator('[data-file="src/parser.ts"]')).toBeVisible()
  await fail(page, 'task.diff')
  await taskDrawer(page).locator('[data-file="src/parser.ts"]').click()
  const dialog = page.getByRole('dialog', { name: 'src/parser.ts' })
  await failed(dialog, 'The diff could not be read.')
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)

  await fail(page, 'task.changes')
  await card(page, 'Build the Tasks page').click()
  await failed(taskDrawer(page), 'The changes could not be read.')
})

test('the epics have no match for words that no epic has, in the strip and in the Epic box', async ({ openFake }) => {
  const page = await openFake('tasks-epics-strip')
  const strip = page.getByRole('region', { name: 'Epics', exact: true })
  await strip.getByRole('searchbox', { name: 'Find an epic by name or id' }).fill('zzz')
  await empty(strip, 'No epic matches.', 'An epic shows here when its title has the words.')
  await page.getByRole('button', { name: 'Epic: Any' }).click()
  const box = page.getByRole('dialog', { name: 'Epics to show' })
  await box.getByRole('searchbox').fill('zzz')
  await empty(box, 'No epic matches.', 'An epic shows here when its title has the words.')
})

test('the Queue that cannot be read says so, and Retry reads it', async ({ openFake }) => {
  const page = await openFake('source-check&fail=queue.list')
  await showOverview(page)
  const alert = await failed(page, 'What waits for you could not be read.')
  await fail(page, 'queue.list', null)
  await alert.getByRole('button', { name: 'Retry' }).click()
  await expect(page.getByRole('group', { name: 'A source that could not be checked' })).toBeVisible()
  await expect(page.getByText('What waits for you could not be read.')).toHaveCount(0)
})

for (const [tab, method, words] of [
  ['General', 'config.get', 'The settings could not be read.'],
  ['Packs', 'config.pack_list', 'The packs could not be read.'],
  ['Agents', 'config.get', 'The agents could not be read.'],
  ['Agents', 'ask.usage', 'Collide could not read the usage and the tests.'],
  ['Agents', 'ui_tools.status', "Collide could not read the endpoint's status."],
] as const) {
  test(`Settings, ${tab}: a failed ${method} is said, and Retry reads it`, async ({ openFake }) => {
    const page = await openFake(`agents&fail=${method}`)
    await settingsTab(page, tab)
    const alert = await failed(page, words)
    await fail(page, method, null)
    await alert.getByRole('button', { name: 'Retry' }).click()
    await expect(page.getByText(words)).toHaveCount(0)
  })
}

test('Share says when it cannot read what it would write', async ({ openFake }) => {
  const page = await openFake('empty-board')
  await fail(page, 'board.init')
  await page.getByLabel('Share with team', { exact: true }).getByRole('button', { name: 'Share with team' }).click()
  await failed(page.getByRole('dialog'), 'Collide could not read what would be written.')
})
