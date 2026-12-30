import { expect, test } from './support/fixtures.ts'
import { openRow, runRow as row } from './support/pages.ts'

// Regression tests for tray opens of runless Queue items (ts-0415-he, r1-2).
const LOOSE_TITLE = 'Confirm: accept proposal plan:pr-0003-km'

test('closed-window reopen with open_item hash opens the specific runless Queue item', async ({ openFake }) => {
  const page = await openFake('overview-review&open_item=q-plan')
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
  await expect(row(page, LOOSE_TITLE)).toHaveAttribute('data-row', 'open')
  await expect(row(page, 'Fix the typo')).toHaveAttribute('data-row', 'shut')
})

test('shell.open_item opens the specific runless item both when already on Overview and from another tab', async ({
  openFake,
}) => {
  const page = await openFake('overview-review')

  // From Tasks (Overview unmounted): shell.open_item mounts Overview with the pending request.
  await page.evaluate(() => {
    window.collideFake.push('shell.open_item', { item: 'q-plan', run: null })
  })
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
  await expect(row(page, LOOSE_TITLE)).toHaveAttribute('data-row', 'open')
  await expect(row(page, 'Fix the typo')).toHaveAttribute('data-row', 'shut')

  // Switch focus to a waiting run while staying on Overview, then click the runless item again.
  await openRow(row(page, 'Fix the typo'))
  await expect(row(page, 'Fix the typo')).toHaveAttribute('data-row', 'open')
  await expect(row(page, LOOSE_TITLE)).toHaveAttribute('data-row', 'shut')

  await page.evaluate(() => {
    window.collideFake.push('shell.open_item', { item: 'q-plan', run: null })
  })
  await expect(row(page, LOOSE_TITLE)).toHaveAttribute('data-row', 'open')
  await expect(row(page, 'Fix the typo')).toHaveAttribute('data-row', 'shut')
})
