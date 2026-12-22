// The ways a person gets around the frame in the browser tests: Tracks, where a quick prompt is written and a run is
// watched, and Queue, where what waits is answered.
import { type Page } from '@playwright/test'
import { expect } from './fixtures.ts'
import type { World } from './world.ts'

/** Opens the world's repository from the page a window with no board shows. */
export async function openRepository(page: Page, world: World) {
  await page.getByLabel('Folder to look at').fill(world.repo)
  await page.getByRole('button', { name: 'Check this folder' }).click()
  await page.getByRole('button', { name: 'Open the board' }).click()
  await expect(page.getByRole('tab', { name: /^Tracks/ })).toBeVisible()
}

export async function showTracks(page: Page) {
  await page.getByRole('tab', { name: /^Tracks/ }).click()
  await expect(page.getByRole('region', { name: 'Tracks' })).toBeVisible()
}

export async function showQueue(page: Page) {
  await page.getByRole('tab', { name: /^Queue/ }).click()
  await expect(page.getByRole('region', { name: 'Queue', exact: true })).toBeVisible()
}

/** Tracks with the quick prompt open: what the agent should do, its budget, its guard and whether to wait. */
export async function openQuickPrompt(page: Page) {
  await showTracks(page)
  await page.getByRole('button', { name: 'New quick prompt' }).first().click()
  await expect(page.getByLabel('What should the agent do?')).toBeVisible()
}

/** Chooses another board in the board menu. */
export async function chooseBoard(page: Page, name: RegExp) {
  await page.getByTitle('Board and code line').click()
  await page.getByRole('dialog', { name: 'Open boards' }).getByRole('button', { name }).click()
}
