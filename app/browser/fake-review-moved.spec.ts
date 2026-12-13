// The review card's red line for a branch the run moved, in Chrome over a fake owner (ts-0263-rd; mock note 77): the
// sentence of each finding, the name shown as written, and Accept, Send back and Discard kept.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

async function openLoopPage(openFake: (world: string) => Promise<Page>) {
  const page = await openFake('run-moved-branch')
  await page.keyboard.press('3')
  await page.getByRole('button', { name: 'Open the Loop page' }).click()
  await expect(page.getByRole('heading', { name: 'What changed' })).toBeVisible()
  return page
}

test('a run that moved main shows the red line, and Accept stays', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  const flag = page.getByRole('note', { name: 'Branches the run changed' })
  await expect(flag).toContainText('Branch main moved while this run worked, and Collide did not move it.')
  await expect(flag).toContainText('It was at 3f2a91c at launch and is at 8d04e7b now.')
  await expect(flag).toContainText('If you did not move it either, the run did. Check before you accept.')
  await expect(flag).not.toContainText('refs/heads/')
  await expect(page.getByRole('button', { name: 'Accept the run', exact: true })).toBeEnabled()
  await expect(page.getByRole('button', { name: 'Send back' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Discard the run' })).toBeVisible()
  await expect(page.getByText("Still yours. The flag stays on the run's record.")).toBeVisible()
})

test('a tag name with markup in it is shown as written, and a deleted branch has its sentence', async ({
  openFake,
}) => {
  const page = await openLoopPage(openFake)
  const flag = page.getByRole('note', { name: 'Branches the run changed' })
  await expect(flag.locator('code', { hasText: 'v<i>2</i>' })).toBeVisible()
  await expect(flag.locator('i')).toHaveCount(0)
  await expect(flag).toContainText('Tag v<i>2</i> was made while this run worked, and Collide did not make it.')
  await expect(flag).toContainText('Branch old was deleted while this run worked, and Collide did not delete it.')
})
