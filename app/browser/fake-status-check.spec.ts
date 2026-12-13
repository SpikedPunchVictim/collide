// The card of a Projects status that board.yaml does not map, and the column of that status, in Chrome over a fake
// owner (ts-0300-rw; mock note 108): the card with its fix and Copy, Dismiss, and the Field's marked column by status
// and its cards under Backlog by category. The fake plays the daemon's answers (`unmappedStatusWorld`); the daemon's
// own rules are the host tests'.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

/** Replaces the clipboard's write with a recorder, before the page loads. */
async function recordClipboard(page: Page) {
  await page.addInitScript(() => {
    const copied: string[] = []
    ;(window as unknown as { copied: string[] }).copied = copied
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: {
        writeText: async (text: string) => {
          copied.push(text)
        },
      },
    })
  })
}

type OpenFake = (world: string, watch?: (page: Page) => void | Promise<void>) => Promise<Page>

async function openLoopPage(openFake: OpenFake) {
  const page = await openFake('unmapped-status', recordClipboard)
  await page.keyboard.press('3')
  await page.getByRole('button', { name: 'Open the Loop page' }).click()
  await expect(page.getByRole('heading', { name: 'Needs you' })).toBeVisible()
  return page
}

const card = (page: Page) => page.getByRole('group', { name: 'A project status the board does not map' })
const answers = (page: Page) => page.evaluate(() => window.collideFake.callsTo('queue.answer'))
const SNIPPET = 'status_mapping:\n  github:\n    categories:\n      review: [Review]'

test('the card names the status, the fix, what happens to its tasks and what a category write does', async ({
  openFake,
}) => {
  const page = await openLoopPage(openFake)
  await expect(card(page)).toBeVisible()
  await expect(card(page)).toContainText('Status not mapped')
  await expect(card(page)).toContainText('collide/github')
  await expect(card(page).getByText('Review is not mapped in github')).toBeVisible()
  await expect(card(page)).toContainText('Its 2 tasks show in a column of its own and count as backlog.')
  await expect(card(page).locator('pre')).toHaveText(SNIPPET)
  await expect(card(page)).toContainText(
    'A category op, such as Done from a menu, never writes Review. A person can still pick it by name.',
  )
  await expect(card(page)).toContainText('Hides it until a restart. The column stays marked.')
})

test('Copy the snippet puts the snippet on the clipboard', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  await card(page).getByRole('button', { name: 'Copy the snippet' }).click()
  expect(await page.evaluate(() => (window as unknown as { copied: string[] }).copied)).toEqual([SNIPPET])
  await expect(card(page).getByRole('button', { name: 'Copy the snippet' })).toHaveText('Copied')
})

test('Dismiss the card removes it and says the column stays marked and the card returns after a restart', async ({
  openFake,
}) => {
  const page = await openLoopPage(openFake)
  await card(page).getByRole('button', { name: 'Dismiss the card' }).click()
  await expect(card(page)).toHaveCount(0)
  await expect(
    page.getByText('Dismissed. It shows again after a restart, while the option stays unmapped.'),
  ).toBeVisible()
  expect(await answers(page)).toEqual([{ item: 'status-check:b-alpha:github:Review', answer: { type: 'dismiss' } }])
  await expect(page.getByText('Nothing is waiting on you.')).toBeVisible()
})

test('the buttons are reached by keyboard in order, and Enter on Dismiss answers it', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  const copy = card(page).getByRole('button', { name: 'Copy the snippet' })
  const dismiss = card(page).getByRole('button', { name: 'Dismiss the card' })
  await copy.focus()
  await page.keyboard.press('Tab')
  await expect(dismiss).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(card(page)).toHaveCount(0)
  expect(await answers(page)).toEqual([{ item: 'status-check:b-alpha:github:Review', answer: { type: 'dismiss' } }])
})

test('a screen reader hears the card as a named group, and Dismiss with what it does', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  await expect(card(page)).toHaveAttribute('role', 'group')
  await expect(card(page).getByRole('button', { name: 'Dismiss the card' })).toHaveAccessibleDescription(
    'Hides it until a restart. The column stays marked.',
  )
})

test('by status, the Field draws the column under the option\'s own name, marked, with its cards', async ({
  openFake,
}) => {
  const page = await openFake('unmapped-status')
  const review = page.getByRole('region', { name: 'Review', exact: true })
  await expect(review).toBeVisible()
  await expect(review).toContainText('Not mapped')
  await expect(review).toContainText('not in board.yaml, counts as backlog')
  await expect(review.locator('[data-card]')).toHaveCount(2)
  const head = review.locator('div.border-dashed').first()
  await expect(head).toHaveCSS('border-bottom-style', 'dashed')
  const todo = page.getByRole('region', { name: 'Todo', exact: true })
  await expect(todo).toContainText('counts as backlog')
  await expect(todo).not.toContainText('Not mapped')
})

test('by category, no column is marked: its cards count under Backlog, each with its own status', async ({
  openFake,
}) => {
  const page = await openFake('unmapped-status')
  await page.getByRole('button', { name: 'All tasks' }).click()
  await page.getByRole('button', { name: /^by-category/ }).click()
  await expect(page.getByRole('heading', { name: 'by-category' })).toBeVisible()
  const backlog = page.getByRole('region', { name: 'Backlog', exact: true })
  await expect(backlog.locator('[data-card]')).toHaveCount(3)
  const polish = backlog.locator('[data-card]', { hasText: 'Polish the banner' })
  await expect(polish).toContainText('Review')
  await expect(page.getByText('Not mapped')).toHaveCount(0)
})
