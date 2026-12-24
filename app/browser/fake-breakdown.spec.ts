// The time breakdown on the Overview over a fake owner (ts-0404-rf): a step of the run's bar shows its own calls, and a bar
// opens its call in the output pane, however far back in the log it is.
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

test('a bar opens its call in the output pane', async ({ openFake }) => {
  const page = await openFake('run-calls')
  await showOverview(page)
  await page.getByRole('button', { name: 'Timeline', exact: true }).click()
  const breakdown = page.getByRole('region', { name: 'Time breakdown' })
  const timeline = breakdown.getByRole('group', { name: 'Timeline' })
  await expect(timeline.getByRole('button')).toHaveCount(4)

  await page.locator('[data-step="implement"]').click()
  await expect(timeline.getByRole('button')).toHaveCount(3)

  const bar = timeline.getByRole('button', { name: /^Bash: cargo test\. Call 1 of 1/ })
  await bar.hover()
  await expect(page.getByRole('tooltip')).toContainText('succeeded')
  await bar.click()
  const output = page.getByRole('list', { name: 'Agent output' })
  const row = output.getByRole('listitem').filter({ hasText: 'implement call c2' })
  await expect(row).toBeInViewport()
  await expect(row).toBeFocused()
})
