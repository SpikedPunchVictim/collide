// The Overview over a fake owner with many runs (ts-0405-fy): the detail of the picked run stays within reach.
import type { Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { runList, showOverview } from './support/pages.ts'

/** The rows of the runs. */
const rows = (page: Page) => runList(page).locator('[data-row]')

test('a long run list opens with the picked run in sight', async ({ openFake }) => {
  const page = await openFake('many-runs')
  await page.setViewportSize({ width: 1280, height: 900 })
  await showOverview(page)
  await expect(rows(page)).toHaveCount(24)
  await expect(page.locator('[data-row="open"] h3')).toBeInViewport()
})

test('the buttons above the list pick the runs that are going or over', async ({ openFake }) => {
  const page = await openFake('many-runs')
  await showOverview(page)
  const runs = rows(page)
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
    counts.push(said)
  }
  expect(counts[0]! + counts[1]!).toBe(total)

  // The choice is kept when the person goes away and comes back.
  await page.getByRole('tab', { name: /Tasks/ }).click()
  await showOverview(page)
  await expect(group.getByRole('button', { name: /^Finished/ })).toHaveAttribute('aria-pressed', 'true')

  if (counts.includes(0)) {
    await group.getByRole('button', { name: / 0$/ }).click()
    await expect(runs).toHaveCount(0)
    await group.getByRole('button', { name: /^All \d+$/ }).click()
    await expect(runs).toHaveCount(total)
  }
})
