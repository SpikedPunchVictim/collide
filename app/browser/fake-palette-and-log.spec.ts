// Command palette over Stage 6a named actions and the daemon log view (ts-0431-nc), in Chrome over a fake owner.
import { expect, test } from './support/fixtures.ts'
import { ACTIONS } from '../src/frame/actions.ts'

const MOD = process.platform === 'darwin' ? 'Meta' : 'Control'

test('command palette lists every named action with its shortcut and refuses unavailable actions', async ({
  openFake,
}) => {
  const page = await openFake('overview')
  await page.keyboard.press(`${MOD}+k`)
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await expect(dialog).toBeVisible()

  const options = dialog.getByRole('option')
  for (const action of ACTIONS) {
    await expect(options.filter({ hasText: action.label })).toHaveCount(1)
  }

  // With no drawer open, drawer-close is disabled and clicking it refuses without closing the palette.
  const closeDrawer = options.filter({ hasText: 'Close the task drawer' })
  await expect(closeDrawer).toHaveAttribute('aria-disabled', 'true')
  // Playwright skips clicking aria-disabled options unless forced; force verifies our click handler also refuses.
  await closeDrawer.click({ force: true })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('alert')).toContainText('No task drawer is open')

  // Escape closes the palette.
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
})

test('command palette finds tasks and runs by id and title, and opens them', async ({ openFake }) => {
  const page = await openFake('overview')

  // Find a task by title fragment and open it in the drawer.
  await page.getByRole('button', { name: /^Commands/ }).click()
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  const search = dialog.getByRole('combobox', { name: 'Search actions, tasks, and runs' })
  await search.fill('Fetch the crate')
  await dialog.getByRole('option').filter({ hasText: 'Task' }).filter({ hasText: 'Fetch the crate' }).click()
  await expect(dialog).toBeHidden()
  await expect(page.getByRole('region', { name: 'Tasks' })).toBeVisible()
  await expect(page.locator('[data-drawer-heading]')).toContainText('Fetch the crate')

  // Now that the drawer is open, drawer-close is enabled in the palette and closes it.
  await page.keyboard.press(`${MOD}+k`)
  await expect(dialog).toBeVisible()
  const closeDrawer = dialog.getByRole('option').filter({ hasText: 'Close the task drawer' })
  await expect(closeDrawer).toHaveAttribute('aria-disabled', 'false')
  await closeDrawer.click()
  await expect(dialog).toBeHidden()
  await expect(page.locator('[data-drawer-heading]')).toHaveCount(0)

  // Find a run by id off Overview and assert that exact run (r-2) is actually opened.
  await page.keyboard.press(`${MOD}+k`)
  await search.fill('r-2')
  await dialog.getByRole('option').filter({ hasText: 'Run' }).filter({ hasText: 'r-2' }).click()
  await expect(dialog).toBeHidden()
  const overview = page.getByRole('region', { name: 'Overview' })
  await expect(overview).toBeVisible()
  await expect(overview.locator('[data-row="open"]')).toContainText('Fix the typo on the start page')

  // Opening a finished run (r-1) while already on Overview with a restrictive filter clears the filter and opens r-1.
  await overview.getByRole('group', { name: 'Runs shown' }).getByRole('button', { name: /^Running/ }).click()
  await page.keyboard.press(`${MOD}+k`)
  await search.fill('r-1')
  await dialog.getByRole('option').filter({ hasText: 'Run' }).filter({ hasText: 'r-1' }).click()
  await expect(dialog).toBeHidden()
  await expect(overview.locator('[data-row="open"]')).toContainText('Fetch the crate')
})

test('command palette closes an epic drawer and disables card navigation outside the Board layout', async ({
  openFake,
}) => {
  const page = await openFake('tasks-epics-strip')
  // Open the Epics pill and pick the first epic to open its drawer.
  await page.getByRole('button', { name: /^Epics/ }).click()
  const strip = page.getByRole('region', { name: 'Epics', exact: true })
  await strip.locator('[data-epic]').first().getByRole('button', { pressed: undefined }).first().click()
  const epicDrawer = page.getByRole('complementary', { name: 'Epic drawer' })
  await expect(epicDrawer).toBeVisible()

  // drawer-close must be enabled and close the epic drawer.
  await page.keyboard.press(`${MOD}+k`)
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  const closeDrawer = dialog.getByRole('option').filter({ hasText: 'Close the task drawer' })
  await expect(closeDrawer).toHaveAttribute('aria-disabled', 'false')
  await closeDrawer.click()
  await expect(dialog).toBeHidden()
  await expect(epicDrawer).toHaveCount(0)

  // Switch to Run order layout: card-* actions must be disabled instead of silently doing nothing.
  await page.getByRole('group', { name: 'Layout' }).getByRole('button', { name: 'Run order', exact: true }).click()
  await expect(page.getByRole('list', { name: 'Run order' }).locator('[data-card]').first()).toBeVisible()
  await page.keyboard.press(`${MOD}+k`)
  await expect(dialog).toBeVisible()
  const cardOpen = dialog.getByRole('option').filter({ hasText: 'Select the card' })
  await expect(cardOpen).toHaveAttribute('aria-disabled', 'true')
  await cardOpen.click({ force: true })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('alert')).toContainText('Switch to the Board layout')
  await page.keyboard.press('Escape')
})

test('command palette filter-search opens closed Filters pill and focuses its search input', async ({
  openFake,
}) => {
  const page = await openFake('overview')
  const filtersBtn = page.getByRole('button', { name: /^Filters/ })
  await expect(filtersBtn).toHaveAttribute('aria-expanded', 'false')

  await page.keyboard.press(`${MOD}+k`)
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await dialog.getByRole('combobox').fill('Search the board')
  await dialog.getByRole('option').filter({ hasText: 'Search the board' }).click()
  await expect(dialog).toBeHidden()

  const filtersPanel = page.getByRole('dialog', { name: 'Filters panel' })
  await expect(filtersPanel).toBeVisible()
  await expect(filtersPanel.locator('input[type="search"]')).toBeFocused()
})

test('double Mod+K preserves the previously focused non-first card for card actions', async ({ openFake }) => {
  const page = await openFake('overview')
  const cards = page.locator('[data-board-columns] [data-card]')
  const count = await cards.count()
  expect(count).toBeGreaterThan(1)

  const secondCard = cards.nth(1)
  const expectedTitle = (await secondCard.locator('span').first().innerText()).trim()
  await secondCard.focus()
  await expect(secondCard).toBeFocused()

  // Press Mod+K twice while already open: paletteLastFocus must stay on secondCard.
  await page.keyboard.press(`${MOD}+k`)
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await expect(dialog).toBeVisible()
  await page.keyboard.press(`${MOD}+k`)
  await expect(dialog).toBeVisible()

  await dialog.getByRole('combobox').fill('Select the card')
  await dialog.getByRole('option').filter({ hasText: 'Select the card' }).click()
  await expect(dialog).toBeHidden()
  await expect(secondCard).toHaveAttribute('aria-current', 'true')
  await expect(page.locator('[data-drawer-heading]')).toContainText(expectedTitle)
})

test('daemon log view opens from the palette, shows omission notices, redacts secrets, and follows new lines', async ({
  openFake,
}) => {
  const page = await openFake('overview')
  await page.keyboard.press(`${MOD}+k`)
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await dialog.getByRole('combobox').fill('daemon log')
  await dialog.getByRole('option').filter({ hasText: 'Show the daemon log' }).click()

  const region = page.getByRole('region', { name: 'Daemon log' })
  await expect(region).toBeVisible()
  const notices = region.getByRole('list', { name: 'Log notices' })
  await expect(notices).toContainText('Older log content not shown: 4 lines, 128 B.')
  await expect(notices).toContainText('1 long line was cut (marked inline).')
  await expect(notices).toContainText('6 B of an unfinished line are held back until complete.')
  await expect(notices).toContainText('1 secret-shaped value was redacted.')

  const lines = region.getByRole('list', { name: 'Daemon log lines' })
  await expect(lines).toContainText('100 daemon started on pid 42')
  await expect(lines).toContainText('101 GITHUB_TOKEN=[redacted]')

  // A new line appended to the daemon log appears automatically while following.
  await page.evaluate(() => window.collideFake.appendLog('102 live followed line'))
  await expect(lines).toContainText('102 live followed line')
})

test('command palette disables filter-search and task entries while FirstRunPage is active over an open board', async ({
  openFake,
}) => {
  const page = await openFake('overview')
  await page.getByRole('button', { name: /alpha/ }).click()
  const menu = page.getByRole('dialog', { name: 'Open boards' })
  await expect(menu).toBeVisible()
  await menu.getByLabel('Folder path').fill('/work/nowhere')
  await menu.getByRole('button', { name: 'Open folder' }).click()
  const firstRun = page.getByLabel('Open a folder', { exact: true })
  await expect(firstRun).toBeVisible()

  await page.keyboard.press(`${MOD}+k`)
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await expect(dialog).toBeVisible()
  const search = dialog.getByRole('combobox', { name: 'Search actions, tasks, and runs' })

  // filter-search must be disabled and refuse without closing the palette or leaving FirstRunPage.
  await search.fill('Search the board')
  const filterSearch = dialog.getByRole('option').filter({ hasText: 'Search the board' })
  await expect(filterSearch).toHaveAttribute('aria-disabled', 'true')
  await filterSearch.click({ force: true })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('alert')).toContainText('Finish opening this folder or choose a board first')

  // Task entries must also be disabled and refuse without closing the palette or queueing a stale drawer open.
  await search.fill('Fetch the crate')
  const taskOption = dialog.getByRole('option').filter({ hasText: 'Task' }).filter({ hasText: 'Fetch the crate' })
  await expect(taskOption).toHaveAttribute('aria-disabled', 'true')
  await taskOption.click({ force: true })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('alert')).toContainText('Finish opening this folder or choose a board first')

  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await expect(firstRun).toBeVisible()

  // Returning to the open board must not reveal a queued Filters panel or task drawer.
  await page.getByRole('button', { name: /alpha/ }).click()
  await expect(menu).toBeVisible()
  await menu.getByRole('button', { name: /alpha/ }).click()
  await expect(firstRun).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'Tasks' })).toBeVisible()
  await expect(page.getByRole('dialog', { name: 'Filters panel' })).toHaveCount(0)
  await expect(page.locator('[data-drawer-heading]')).toHaveCount(0)
})

test('command palette disables filter-search on an empty board and refuses without queuing a request', async ({
  openFake,
}) => {
  const page = await openFake('empty-board')
  await expect(page.getByLabel('Empty board')).toBeVisible()

  await page.keyboard.press(`${MOD}+k`)
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await expect(dialog).toBeVisible()
  await dialog.getByRole('combobox', { name: 'Search actions, tasks, and runs' }).fill('Search the board')
  const filterSearch = dialog.getByRole('option').filter({ hasText: 'Search the board' })
  await expect(filterSearch).toHaveAttribute('aria-disabled', 'true')
  await filterSearch.click({ force: true })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('alert')).toContainText('No tasks on this board yet')

  await page.keyboard.press('Enter')
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('alert')).toContainText('No tasks on this board yet')
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await expect(page.getByLabel('Empty board')).toBeVisible()
  await expect(page.getByRole('dialog', { name: 'Filters panel' })).toHaveCount(0)
})

test('command palette disables filter-search while a board is loading and does not open Filters after switching to a board with tasks', async ({
  openFake,
}) => {
  const page = await openFake('desk-switch')
  await expect(page.locator('[data-board-columns] [data-card]').first()).toBeVisible()

  // Switch to beta, whose tasks never finish loading (`tasksPage.data === null`).
  await page.getByRole('button', { name: /alpha/ }).click()
  const menu = page.getByRole('dialog', { name: 'Open boards' })
  await expect(menu).toBeVisible()
  await menu.getByRole('button', { name: /beta/ }).click()
  await expect(page.locator('[data-list-state="loading"]')).toBeVisible()

  await page.keyboard.press(`${MOD}+k`)
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await expect(dialog).toBeVisible()
  await dialog.getByRole('combobox', { name: 'Search actions, tasks, and runs' }).fill('Search the board')
  const filterSearch = dialog.getByRole('option').filter({ hasText: 'Search the board' })
  await expect(filterSearch).toHaveAttribute('aria-disabled', 'true')
  await filterSearch.click({ force: true })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('alert')).toContainText('The board is not loaded yet')

  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()

  // Switching back to alpha (which has tasks) must not open the Filters panel.
  await page.getByRole('button', { name: /beta/ }).click()
  await expect(menu).toBeVisible()
  await menu.getByRole('button', { name: /alpha/ }).click()
  await expect(page.locator('[data-board-columns] [data-card]').first()).toBeVisible()
  await expect(page.getByRole('dialog', { name: 'Filters panel' })).toHaveCount(0)
})
