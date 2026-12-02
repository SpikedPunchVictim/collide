// The review card's patch drawn as lines in Chrome over a fake owner (ts-0242-dl): a picked file shows its patch with
// the diff window's lines, an added line marked as added, a long line wrapped so the page does not scroll sideways.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

async function openLoopPage(openFake: (world: string) => Promise<Page>) {
  const page = await openFake('run-follow-ups')
  await page.keyboard.press('3')
  await page.getByRole('button', { name: 'Open the Loop page' }).click()
  await expect(page.getByRole('heading', { name: 'What changed' })).toBeVisible()
  return page
}

test('a picked file shows its patch as lines, an added line marked as added', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  await page.getByRole('button', { name: /^src\/a\.ts/ }).click()
  const lines = page.locator('[data-diff="changes"]')
  await expect(lines).toBeVisible()
  await expect(lines.locator('[data-kind="hunk"]')).toHaveText(/@@ -1 \+1 @@/)
  const added = lines.locator('[data-kind="add"]')
  await expect(added).toHaveCount(1)
  await expect(added).toContainText('new')
  await expect(added).toContainText('+')
  await expect(added).toHaveAttribute('data-line', '1')
  await expect(lines.locator('[data-kind="del"]')).toContainText('old')
  await expect(page.locator('pre')).toHaveCount(0)
})

test('a line wider than the page wraps, and the page does not scroll sideways', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  await page.getByRole('button', { name: /ts-0302-cc-document-the-flags\.md/ }).click()
  const added = page.locator('[data-diff="changes"] [data-kind="add"]').last()
  await expect(added).toContainText('wordwordword')
  const box = await added.boundingBox()
  expect(box!.height).toBeGreaterThan(40)
  const size = await page.evaluate(() => ({ wide: document.documentElement.scrollWidth, view: window.innerWidth }))
  expect(size.wide).toBeLessThanOrEqual(size.view)
  expect(box!.x + box!.width).toBeLessThanOrEqual(size.view)
})
