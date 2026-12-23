// The time breakdown on Tracks over a fake owner (ts-0404-rf): a phase of a run's row shows its own calls, and a bar
// opens its call in the output pane, however far back in the log it is.
import { expect, test } from './support/fixtures.ts'
import { showTracks } from './support/pages.ts'

test('a bar opens its call in the output pane', async ({ openFake }) => {
  const page = await openFake('run-calls')
  await showTracks(page)
  const breakdown = page.getByRole('region', { name: 'Time breakdown' })
  const timeline = breakdown.getByRole('group', { name: 'Timeline' })
  await expect(timeline.getByRole('button')).toHaveCount(4)

  await page.getByRole('button', { name: 'Time of phase implement' }).click()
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
