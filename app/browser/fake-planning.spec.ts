// The Planning tab in Chrome over a fake owner (ts-0544-pc): start a plan from words, answer, edit, ask for the tasks,
// accept, list only the parts with no task, and keep what is typed over an update. The worlds are in
// `test/support/planning-world.ts`; what is on the page is read by role and name, as a person reads it.
import { type Page } from '@playwright/test'
import { onDay } from './support/day.ts'
import { expect, test } from './support/fixtures.ts'

type Open = (world: string, watch?: (page: Page) => Promise<void>) => Promise<Page>

async function open(openFake: Open, world = 'planning-talk') {
  const page = await openFake(world, onDay(2026, 11, 30))
  await expect(page.getByRole('region', { name: 'Tasks' })).toBeVisible()
  await page.keyboard.press('4')
  await expect(page.getByRole('heading', { name: 'Planning', level: 1 })).toBeVisible()
  return page
}

const BOX = 'What do you want to build?'
const plans = (page: Page) => page.getByRole('navigation', { name: 'Plans' })
const plan = (page: Page) => page.getByRole('region', { name: 'The plan' })
const openPlan = (page: Page) => plans(page).getByRole('button', { name: /Board UI before GitHub/ }).click()
const calls = (page: Page) => page.evaluate(() => window.collideFake.calls())

test('a plan starts from the person’s words, with the keyboard alone', async ({ openFake }) => {
  const page = await open(openFake)
  await page.getByLabel(BOX).fill('A night mode')
  await page.getByLabel(BOX).press('ControlOrMeta+Enter')
  await expect(page.getByRole('region', { name: 'Planning session' })).toBeVisible()
  await expect(plan(page)).toBeVisible()
  expect(await calls(page)).toEqual(expect.arrayContaining(['task.create', 'desk.plan']))
})

test('the person answers, edits, adds a part, and then accepts', async ({ openFake }) => {
  const page = await open(openFake)
  await expect(plans(page)).toContainText('1 to answer')
  await openPlan(page)
  const accept = plan(page).getByRole('button', { name: 'Accept the plan' })
  await expect(accept).toBeDisabled()
  await expect(plan(page)).toContainText('Answer 1 question first.')

  await plan(page).getByRole('button', { name: /Drop it/ }).click()
  await expect(accept).toBeEnabled()

  await plan(page).getByRole('button', { name: 'Edit Saved views' }).click()
  await plan(page).getByRole('textbox', { name: 'Title' }).fill('Kept views')
  await plan(page).getByRole('textbox', { name: 'Summary' }).fill('A view is kept by name.')
  await plan(page).getByRole('button', { name: 'Save' }).click()
  await expect(plan(page)).toContainText('Kept views')

  await plan(page).getByRole('button', { name: 'Add a part' }).click()
  await plan(page).getByRole('textbox', { name: 'Title' }).fill('Night colours')
  await plan(page).getByRole('textbox', { name: 'Summary' }).fill('A dark set.')
  await plan(page).getByRole('button', { name: 'Add', exact: true }).click()
  await expect(plan(page)).toContainText('Night colours')

  await accept.click()
  await expect(plan(page)).toContainText('This plan is accepted.')
})

test('asking for the missing tasks types the request into the conversation, unsent', async ({ openFake }) => {
  const page = await open(openFake)
  await openPlan(page)
  await plan(page).getByRole('button', { name: 'Ask for the missing tasks' }).click()
  await expect(page.getByRole('region', { name: 'Planning session' })).toContainText('Make a task for each part')
  const called = await calls(page)
  expect(called.filter((method) => method === 'run.terminal_input')).toHaveLength(1)
})

test('what the person is typing is kept over an update of the page', async ({ openFake }) => {
  const page = await open(openFake)
  await page.getByLabel(BOX).fill('Half a thought')
  await openPlan(page)
  await plan(page).getByRole('button', { name: 'Edit Saved views' }).click()
  await plan(page).getByRole('textbox', { name: 'Title' }).fill('Half a ti')
  // Answering the question writes, and the page reads the board again.
  await plan(page).getByRole('button', { name: /Drop it/ }).click()
  await expect(plan(page)).toContainText('answered')
  await expect(plan(page).getByRole('textbox', { name: 'Title' })).toHaveValue('Half a ti')
  await plans(page).getByRole('button', { name: 'New plan' }).click()
  await expect(page.getByLabel(BOX)).toHaveValue('Half a thought')
})

test('what we’re building can show only the parts with no task', async ({ openFake }) => {
  const page = await open(openFake, 'planning')
  await plans(page).getByRole('button', { name: 'What we’re building' }).click()
  const rows = page.locator('tr[data-feature]')
  const all = await rows.count()
  await page.getByRole('checkbox', { name: 'Show only parts with no task' }).check()
  await expect(rows.filter({ hasText: 'no task yet' })).toHaveCount(await rows.count())
  expect(await rows.count()).toBeLessThan(all)
  await expect(page.getByText('looks like Settings')).toBeVisible()
})

test('the page fits 800 by 600', async ({ openFake }) => {
  const page = await open(openFake)
  await page.setViewportSize({ width: 800, height: 600 })
  await openPlan(page)
  await plan(page).getByRole('button', { name: 'Open the conversation' }).click()
  await expect(plan(page).getByRole('button', { name: 'Accept the plan' })).toBeInViewport()
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(800)
})

test('an answered question is offered to the instructions, and only a confirm writes it', async ({ openFake }) => {
  const page = await open(openFake)
  await openPlan(page)
  await plan(page).getByRole('button', { name: /Drop it/ }).click()

  await page.getByRole('button', { name: 'Add to instructions' }).click()
  const dialog = page.getByRole('dialog', { name: 'Save to repo instructions' })
  await expect(dialog.getByLabel('Target instruction file')).toHaveValue('CLAUDE.md')
  await expect(dialog.getByLabel(/Rule to append/)).toHaveValue(/Drop it/)
  expect(await calls(page)).not.toContain('board.promote_ruling')

  await dialog.getByRole('button', { name: 'Save rule' }).click()
  await expect(dialog).toHaveCount(0)
  expect(await calls(page)).toContain('board.promote_ruling')
})
