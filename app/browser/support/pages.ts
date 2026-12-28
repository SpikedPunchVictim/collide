// The ways a person gets around the frame in the browser tests: the Overview, where a quick prompt is written, a run is
// watched and what waits is answered.
import { type Locator, type Page } from '@playwright/test'
import { expect } from './fixtures.ts'
import type { World } from './world.ts'

/** Opens the world's repository from the page a window with no board shows. */
export async function openRepository(page: Page, world: World) {
  await page.getByLabel('Folder to look at').fill(world.repo)
  await page.getByRole('button', { name: 'Check this folder' }).click()
  await page.getByRole('button', { name: 'Open the board' }).click()
  await expect(page.getByRole('tab', { name: /^Tasks/ })).toBeVisible()
}

export async function showOverview(page: Page) {
  await page.getByRole('button', { name: /^Overview/ }).click()
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
}

/** The rows of the Overview, in a section for each project. */
export const runList = (page: Page) => page.getByRole('group', { name: 'Runs by project' })

/** The row of a run or of a card with no run, by words of its line. */
export const runRow = (page: Page, words: string) =>
  runList(page).locator('[data-row]').filter({ has: page.locator('h3', { hasText: words }) })

/** The line of a row, which opens and closes it. */
export const rowLine = (row: Locator) => row.locator('h3 > button')

/** Opens a row, unless it is the one the page opened by itself. */
export async function openRow(row: Locator) {
  await expect(runList(row.page()).locator('[data-row="open"]')).toHaveCount(1)
  await openShut(row)
}

/** Opens a row on a page where none may be open. */
export async function openShut(row: Locator) {
  if ((await rowLine(row).getAttribute('aria-expanded')) !== 'true') await rowLine(row).click()
  await expect(rowLine(row)).toHaveAttribute('aria-expanded', 'true')
}

/** Shows a tab of the open row: what waits is `Needs you`, or `Review` for a review. */
export async function openTab(page: Page, name: RegExp | string) {
  await runList(page).getByRole('tab', { name }).click()
}
export const NEEDS = /^(Needs you|Review)/

/** The Overview with the quick prompt open: what the agent should do, its budget, its guard and whether to wait. */
export async function openQuickPrompt(page: Page) {
  await showOverview(page)
  await page.getByRole('button', { name: 'New quick prompt' }).first().click()
  await expect(page.getByLabel('What should the agent do?')).toBeVisible()
}

/** Chooses another board in the board menu. */
export async function chooseBoard(page: Page, name: RegExp) {
  await page.getByTitle('Board and code line').click()
  await page.getByRole('dialog', { name: 'Open boards' }).getByRole('button', { name }).click()
}

/** The dock open on the Desk, from the one button of the top bar (`ts-0572-oa`). */
export async function openDesk(page: Page) {
  const desk = page.getByRole('button', { name: /^The Desk/ })
  if ((await desk.getAttribute('aria-expanded')) !== 'true') await desk.click()
}

/** The Ask button, in the dock. */
export const askButton = (page: Page) =>
  page.getByRole('complementary', { name: 'Dock' }).getByRole('button', { name: /^(Ask an agent|Asking…)/ })

/** Opens the Ask box. */
export async function openAsk(page: Page) {
  await openDesk(page)
  await askButton(page).click()
}
