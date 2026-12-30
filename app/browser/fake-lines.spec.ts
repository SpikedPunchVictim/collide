// The Lines control over two open boards (0.11; revision 22; ts-0417-gj).
import type { Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { runList, runRow } from './support/pages.ts'

const showOverview = async (page: Page) => {
  await page.keyboard.press('0')
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
}

const overviewBadge = (page: Page) => page.getByRole('button', { name: /^Overview/ })
const linesButton = (page: Page) => page.getByRole('button', { name: /^Lines:/ })
const boardButton = (page: Page) => page.getByTitle('Board and code line')
const hiddenBanner = (page: Page) => page.getByRole('status', { name: 'Hidden waiting items' })

test('filtering to one line keeps hidden counts, o shows the item without changing controls, and choice persists', async ({
  openFake,
}) => {
  const page = await openFake('overview')
  await showOverview(page)

  // Starts on all lines; badge counts both boards' waiting items (alpha q-2 and beta q-5).
  await expect(linesButton(page)).toHaveText(/All lines/)
  await expect(overviewBadge(page)).toContainText('2')
  await expect(runList(page).getByRole('region', { name: 'alpha' })).toBeVisible()
  await expect(runList(page).getByRole('region', { name: 'beta' })).toBeVisible()
  await expect(hiddenBanner(page)).toHaveCount(0)

  // Select the active line (alpha · main).
  await linesButton(page).click()
  const popover = page.getByRole('dialog', { name: 'Lines shown' })
  await popover.getByRole('button', { name: /Selected line/ }).click()

  await expect(linesButton(page)).toHaveText(/alpha · main/)
  await expect(runList(page).getByRole('region', { name: 'alpha' })).toBeVisible()
  await expect(runList(page).getByRole('region', { name: 'beta' })).toHaveCount(0)

  // Badge and hidden-items link still count beta's waiting item.
  await expect(overviewBadge(page)).toContainText('2')
  await expect(hiddenBanner(page)).toContainText('1 waiting item hidden on another line')

  // Pressing `o` reveals and opens beta's waiting item with its line named, without changing selector or Lines control.
  await page.keyboard.press('o')
  const revealedRow = runRow(page, 'Sort the berths')
  await expect(revealedRow).toBeVisible()
  await expect(revealedRow).toHaveAttribute('data-row', 'open')
  await expect(revealedRow).toContainText('Hidden · beta · main')
  await expect(page.getByText('cargo fetch --locked')).toBeVisible()
  await expect(boardButton(page)).toContainText('alpha')
  await expect(linesButton(page)).toHaveText(/alpha · main/)
  await expect(overviewBadge(page)).toContainText('2')
  await expect(hiddenBanner(page)).toContainText('1 waiting item hidden on another line')

  // The hidden-items link expands to list the item with its line tag.
  await hiddenBanner(page).getByRole('button', { name: 'Show' }).click()
  await expect(hiddenBanner(page)).toContainText('beta · main')

  // The choice is kept across tab switches and page reloads.
  await page.getByRole('tab', { name: /Tasks/ }).click()
  await showOverview(page)
  await expect(linesButton(page)).toHaveText(/alpha · main/)
  await page.reload()
  await showOverview(page)
  await expect(linesButton(page)).toHaveText(/alpha · main/)
  await expect(overviewBadge(page)).toContainText('2')
  await expect(hiddenBanner(page)).toContainText('1 waiting item hidden on another line')

  // Hand-picked set grouped by board: switch to beta · main only and verify persistence.
  await linesButton(page).click()
  const picker = page.getByRole('dialog', { name: 'Lines shown' })
  await picker.getByRole('checkbox', { name: 'alpha · main' }).uncheck()
  await picker.getByRole('checkbox', { name: 'beta · main' }).check()
  await page.keyboard.press('Escape')
  await expect(linesButton(page)).toHaveText(/beta · main/)
  await expect(runList(page).getByRole('region', { name: 'beta' })).toBeVisible()
  await expect(runList(page).getByRole('region', { name: 'alpha' })).toHaveCount(0)
  await expect(overviewBadge(page)).toContainText('2')
  await expect(hiddenBanner(page)).toContainText('1 waiting item hidden on another line')

  // Returning to All lines shows both boards and clears the hidden-items banner.
  await linesButton(page).click()
  await page.getByRole('dialog', { name: 'Lines shown' }).getByRole('button', { name: /All lines/ }).click()
  await expect(linesButton(page)).toHaveText(/All lines/)
  await expect(runList(page).getByRole('region', { name: 'alpha' })).toBeVisible()
  await expect(runList(page).getByRole('region', { name: 'beta' })).toBeVisible()
  await expect(hiddenBanner(page)).toHaveCount(0)
})
