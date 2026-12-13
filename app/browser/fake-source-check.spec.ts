// The card of a source that could not be checked, in Chrome over a fake owner (ts-0289-fe; mock note 100): the card
// with the pack, the reason, the command and Copy, the tasks that stay, and Retry and Dismiss. The fake plays the
// daemon's answers (`sourceCheckWorld`); the daemon's own rules are the host tests'.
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

async function openLoopPage(openFake: OpenFake, world: string) {
  const page = await openFake(world, recordClipboard)
  await page.keyboard.press('3')
  await page.getByRole('button', { name: 'Open the Loop page' }).click()
  await expect(page.getByRole('heading', { name: 'Needs you' })).toBeVisible()
  return page
}

const card = (page: Page) => page.getByRole('group', { name: 'A source that could not be checked' })
const answers = (page: Page) => page.evaluate(() => window.collideFake.callsTo('queue.answer'))

test('the card names the source, why, the command with Copy, and what stays', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'source-check')
  await expect(card(page)).toBeVisible()
  await expect(card(page)).toContainText('Source unreachable')
  await expect(card(page)).toContainText('collide/github · since ')
  await expect(card(page).getByText('Sign in again to check github')).toBeVisible()
  await expect(card(page).locator('code').first()).toHaveText('gh auth login')
  await expect(card(page)).toContainText('3 tasks from it stay on the board as of the last check. Nothing is removed.')
  await expect(card(page)).toContainText('Checks github now. A good check clears this card.')
  await expect(card(page)).toContainText(
    'Hides it until the source is fresh and fails again. A restart shows it again.',
  )
  await card(page).getByRole('button', { name: 'Copy the command' }).click()
  expect(await page.evaluate(() => (window as unknown as { copied: string[] }).copied)).toEqual(['gh auth login'])
})

test('Retry that finds the source fresh clears the card and says so', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'source-check')
  await card(page).getByRole('button', { name: 'Retry' }).click()
  await expect(card(page)).toHaveCount(0)
  await expect(page.getByText('github checked: it is fresh. The card is gone.')).toBeVisible()
  expect(await answers(page)).toEqual([{ item: 'source-check:b-alpha:github', answer: { type: 'retry' } }])
})

test('Retry that finds it still stale keeps the card and says so', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'source-check-stale')
  await card(page).getByRole('button', { name: 'Retry' }).click()
  await expect(page.getByText('github still could not be checked. The card stays, and so do its tasks.')).toBeVisible()
  await expect(card(page)).toBeVisible()
})

test('Dismiss hides the card and says it shows again when the source fails again', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'source-check')
  await card(page).getByRole('button', { name: 'Dismiss the card' }).click()
  await expect(card(page)).toHaveCount(0)
  await expect(
    page.getByText('Dismissed. It shows again if github is fresh and fails again, or after a restart.'),
  ).toBeVisible()
  expect(await answers(page)).toEqual([{ item: 'source-check:b-alpha:github', answer: { type: 'dismiss' } }])
})
