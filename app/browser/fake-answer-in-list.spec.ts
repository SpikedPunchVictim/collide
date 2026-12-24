// A request that is answered, or that fails, in Chrome over a fake owner (ts-0531-qa). Two runs wait: the Overview shows
// the newer one, and the older one is opened from its row in the list.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

const fail = (page: Page, method: string, words: string | null) =>
  page.evaluate(([m, w]) => window.collideFake.fail(m!, w!), [method, words] as const)
const runs = (page: Page) => page.getByRole('navigation', { name: 'Runs by project' })
const other = (page: Page) => runs(page).locator('button:not([aria-expanded]):not([aria-current])')
const asked = (page: Page) => page.getByText('cargo fetch --locked')

async function openOverview(openFake: (world: string) => Promise<Page>) {
  const page = await openFake('two-asks')
  await showOverview(page)
  await expect(page.getByText('pnpm test')).toBeVisible()
  await expect(other(page)).toHaveCount(1)
  return page
}

test('a request of another run is answered once its run is picked, and the page goes on', async ({ openFake }) => {
  const page = await openOverview(openFake)
  await other(page).click()
  await expect(asked(page)).toBeVisible()
  await page.getByRole('button', { name: 'Allow the request once' }).click()
  await expect(asked(page)).toHaveCount(0)
  await expect(page.getByText('Allowed once. The agent carries on.')).toBeVisible()
  await expect(page.getByText('pnpm test')).toBeVisible()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('queue.answer'))).toEqual([
    { item: 'q-1', answer: { type: 'permission', reply: { type: 'allow' } } },
  ])
})

test('an answer that fails says why, and can be given again', async ({ openFake }) => {
  const page = await openOverview(openFake)
  await other(page).click()
  await expect(asked(page)).toBeVisible()
  await fail(page, 'queue.answer', 'The agent is gone.')
  await page.getByRole('button', { name: 'Deny the request' }).click()
  await expect(page.getByRole('alert')).toContainText('The agent is gone.')
  await fail(page, 'queue.answer', null)
  await page.getByRole('button', { name: 'Deny the request' }).click()
  await expect(asked(page)).toHaveCount(0)
  await expect(page.getByText('Denied. The agent is told no, and the run goes on.')).toBeVisible()
})

test('a run that cannot be opened says why, then opens', async ({ openFake }) => {
  const page = await openOverview(openFake)
  await fail(page, 'run.get', 'The daemon did not answer.')
  await other(page).click()
  await expect(page.getByRole('alert')).toContainText('The daemon did not answer.')
  await fail(page, 'run.get', null)
  await other(page).click()
  await expect(asked(page)).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
})

test('a request is found and answered from the keyboard alone', async ({ openFake }) => {
  const page = await openFake('two-asks')
  await page.keyboard.press('0')
  await expect(page.getByText('pnpm test')).toBeVisible()
  await other(page).focus()
  await page.keyboard.press('Enter')
  await expect(asked(page)).toBeVisible()
  await page.getByRole('button', { name: 'Allow the request once' }).focus()
  await page.keyboard.press('Enter')
  await expect(page.getByText('Allowed once. The agent carries on.')).toBeVisible()
})
