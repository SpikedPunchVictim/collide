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

  // Find a run by id and jump to it on the Overview.
  await page.keyboard.press(`${MOD}+k`)
  await search.fill('r-2')
  await dialog.getByRole('option').filter({ hasText: 'Run' }).filter({ hasText: 'r-2' }).click()
  await expect(dialog).toBeHidden()
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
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
