// The changed files of a run that waits for review, over a fake owner (ts-0533-fl).
import { expect, test } from './support/fixtures.ts'
import { showOverview } from './support/pages.ts'

test('a long list of changed files is compact and scrolls by itself', async ({ openFake }, info) => {
  const page = await openFake('run-many-files')
  await page.setViewportSize({ width: 1280, height: 900 })
  await showOverview(page)
  const list = page.getByRole('list', { name: 'Changed files' })
  await expect(list.getByRole('listitem')).toHaveCount(200)
  const box = (await list.boundingBox())!
  expect(box.height).toBeLessThanOrEqual(900 * 0.4 + 1)
  const row = list.getByRole('button').first()
  const rowBox = (await row.boundingBox())!
  expect(rowBox.height).toBeLessThanOrEqual(28)
  // The counts end at the right edge of the row.
  const counts = (await row.getByText('changed, 65 added, 6 removed').boundingBox())!
  expect(rowBox.x + rowBox.width - counts.x - counts.width).toBeLessThan(16)

  // The keyboard reaches a file far down, and the list scrolls to it.
  const last = list.getByRole('button').last()
  await last.focus()
  await expect(last).toBeInViewport()
  await page.keyboard.press('Enter')
  await expect(last).toHaveAttribute('aria-pressed', 'true')
  await page.screenshot({ path: info.outputPath('files.png') })
})
