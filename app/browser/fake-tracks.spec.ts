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

test('the buttons above the list pick the runs that are going or over', async ({ openFake }) => {
  const page = await openFake('many-runs')
  await showTracks(page)
  const runs = page.getByRole('article', { name: /^Run r-/ })
  const group = page.getByRole('group', { name: 'Runs shown' })
  const total = await runs.count()
  const counts: number[] = []
  for (const word of ['Running', 'Finished']) {
    const button = group.getByRole('button', { name: new RegExp(`^${word} \\d+$`) })
    await button.focus()
    await page.keyboard.press('Enter')
    await expect(button).toHaveAttribute('aria-pressed', 'true')
    const said = Number((await button.textContent())!.split(' ')[1])
    await expect(runs).toHaveCount(said)
    // The run that is open stays open, whether or not the list holds it.
    await expect(page.getByRole('heading', { name: 'The run' })).toBeVisible()
    counts.push(said)
  }
  expect(counts[0]! + counts[1]!).toBe(total)

  // The choice is kept when the person goes away and comes back.
  await page.getByRole('tab', { name: /Tasks/ }).click()
  await showTracks(page)
  await expect(group.getByRole('button', { name: /^Finished/ })).toHaveAttribute('aria-pressed', 'true')

  if (counts.includes(0)) {
    await group.getByRole('button', { name: / 0$/ }).click()
    await page.getByRole('button', { name: 'Show all runs' }).click()
    await expect(runs).toHaveCount(total)
  }
})
