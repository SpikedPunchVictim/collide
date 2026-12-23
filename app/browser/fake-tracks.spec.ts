// Tracks over a fake owner with many runs (ts-0405-fy): the detail of the picked run stays within reach.
import { expect, test } from './support/fixtures.ts'
import { showTracks } from './support/pages.ts'

test('a long run list scrolls by itself and leaves the picked run in sight', async ({ openFake }) => {
  const page = await openFake('many-runs')
  await page.setViewportSize({ width: 1280, height: 900 })
  await showTracks(page)
  await expect(page.getByRole('article', { name: /^Run r-/ })).toHaveCount(24)
  await expect(page.getByRole('heading', { name: 'The run' })).toBeInViewport()
})
