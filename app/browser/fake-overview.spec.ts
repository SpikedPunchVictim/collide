import type { Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

// The Overview (ts-0540-ov) over the fake owner: two boards with a waiting, a working, a quiet and a failed run, and a
// third with none.
const show = async (page: Page) => {
  await page.keyboard.press('0')
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
}
const list = (page: Page) => page.getByRole('navigation', { name: 'Runs by project' })
const project = (page: Page, name: string) => list(page).getByRole('region', { name })
const row = (page: Page, words: string) => list(page).getByRole('button', { name: new RegExp(words) })

const callsTo = (page: Page, method: string): Promise<unknown[]> =>
  page.evaluate((name) => window.collideFake.callsTo(name), method)

test('every project has its section, with the runs that wait first and a quiet run marked', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  await expect(page.getByText('2 waiting for you · 4 going · 1 may be stuck')).toBeVisible()
  await expect(project(page, 'alpha').getByRole('button').nth(1)).toContainText('Fix the typo on the start page')
  await expect(row(page, 'Move the harbor list')).toContainText('May be stuck: no output for')
  await expect(project(page, 'gamma')).toContainText('No runs yet.')
  await expect(project(page, 'gone')).toContainText('Its folder was not found.')
})

test('a request is answered here, and the page goes on to what has waited longest', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  await row(page, 'Fix the typo').click()
  await expect(page.getByText('pnpm test')).toBeVisible()
  await page.getByRole('button', { name: 'Allow the request once' }).click()
  await expect(page.getByText('cargo fetch --locked')).toBeVisible()
  await expect(page.getByText('Allowed once. The agent carries on.')).toBeVisible()
  await expect(row(page, 'Sort the berths')).toHaveAttribute('aria-current', 'true')
})

test('a finished run is accepted here, from its changes', async ({ openFake }) => {
  const page = await openFake('overview-review')
  await show(page)
  await row(page, 'Fix the typo').click()
  await expect(page.getByRole('button', { name: /src\/a\.ts/ })).toBeVisible()
  await page.getByRole('button', { name: 'Accept the run', exact: true }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toMatchObject([{ item: 'q-review', answer: { type: 'accept' } }])
})

test('a finished run is sent back here', async ({ openFake }) => {
  const page = await openFake('overview-review')
  await show(page)
  await row(page, 'Fix the typo').click()
  await page.getByLabel('What should change?').fill('Also fix the title.')
  await page.getByRole('button', { name: 'Send back' }).click()
  await expect
    .poll(() => callsTo(page, 'queue.answer'))
    .toMatchObject([{ item: 'q-review', answer: { type: 'reprompt', prompt: 'Also fix the title.' } }])
})

test('a finished run is discarded here, on the second press', async ({ openFake }) => {
  const page = await openFake('overview-review')
  await show(page)
  await row(page, 'Fix the typo').click()
  await page.getByRole('button', { name: 'Discard the run' }).click()
  expect(await callsTo(page, 'queue.answer')).toEqual([])
  await page.getByRole('group', { name: 'Confirm discard' }).getByRole('button', { name: /delete/i }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toMatchObject([{ item: 'q-review', answer: { type: 'discard' } }])
})

test('what belongs to no run is listed and opens at the right', async ({ openFake }) => {
  const page = await openFake('overview-review')
  await show(page)
  await row(page, 'Confirm: accept proposal').click()
  await expect(page.getByRole('heading', { name: 'Needs you' })).toBeVisible()
  await expect(page.getByRole('region', { name: 'Overview' }).getByText('Confirm: accept proposal')).toHaveCount(2)
})

test('a project folds, and its count stays', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  await project(page, 'beta').getByRole('button', { name: /beta/ }).click()
  await expect(row(page, 'Sort the berths')).toHaveCount(0)
  await expect(project(page, 'beta')).toContainText('1 waiting')
})

test('the task of a run in another project opens over the page, and Escape closes it', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  await row(page, 'Sort the berths').click()
  await page.getByRole('button', { name: 'Open the task' }).click()
  await expect(page.getByRole('complementary').getByText('Sort the berths').first()).toBeVisible()
  // It follows the run picked.
  await row(page, 'Fix the typo').click()
  await expect(page.getByRole('complementary').getByText('Fix the typo on the start page').first()).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('complementary')).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
})

for (const width of [1280, 1000, 800]) {
  test(`nothing is cut off at ${width} wide`, async ({ openFake }) => {
    const page = await openFake('overview')
    await page.setViewportSize({ width, height: 900 })
    await show(page)
    await row(page, 'Fix the typo').click()
    await expect(page.getByText('pnpm test')).toBeVisible()
    expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0)
    if (process.env['OV_SHOT']) await page.screenshot({ path: `${process.env['OV_SHOT']}/ovreal-${width}.png` })
  })
}
