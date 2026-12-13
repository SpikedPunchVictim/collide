// The budget of a prompt run in Chrome over a fake owner (ts-0235-bk): the "Stop at $" field and what it sends, the
// reason beside a bad amount, the cost on the review card, and the words of a run that stopped at its budget. What the
// client called is read back from the fake (`window.collideFake`), as `fake-first-run.spec.ts` does.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

function callsTo(page: Page, method: string): Promise<unknown[]> {
  return page.evaluate((name) => window.collideFake.callsTo(name), method)
}

async function openLoopPage(openFake: (world: string) => Promise<Page>, world: string) {
  const page = await openFake(world)
  await page.keyboard.press('3')
  await page.getByRole('button', { name: 'Open the Loop page' }).click()
  await expect(page.getByRole('combobox', { name: 'Repository' })).toBeVisible()
  return page
}

const field = (page: Page) => page.getByLabel('Stop at $')
const start = (page: Page) => page.getByRole('button', { name: 'Start the run', exact: true })

test('the field starts at 2.50, and a changed amount is what the run starts with', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'two-boards')
  await expect(field(page)).toHaveValue('2.50')
  await page.getByLabel('What should the agent do?').fill('Fix the typo')
  await field(page).fill('1.25')
  await start(page).click()
  await expect.poll(() => callsTo(page, 'run.start')).toEqual([
    { board: 'b-alpha', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 1.25, presence: 'present' },
  ])
})

test('an amount that is not above zero says why beside the field, and Start stays off', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'two-boards')
  await page.getByLabel('What should the agent do?').fill('Fix the typo')
  await expect(start(page)).toBeEnabled()
  for (const [typed, why] of [
    ['', 'Type the most this run may cost, in dollars.'],
    ['0', 'The budget must be above $0.'],
    ['-2', 'The budget must be above $0.'],
    ['lots', '"lots" is not an amount in dollars.'],
  ]) {
    await field(page).fill(typed!)
    await expect(page.getByText(why!)).toBeVisible()
    await expect(start(page)).toBeDisabled()
  }
  await field(page).fill('3')
  await expect(start(page)).toBeEnabled()
  expect(await callsTo(page, 'run.start')).toEqual([])
})

test('a finished run shows what it cost, from its record', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'run-cost')
  await expect(page.getByText('Cost $0.84')).toBeVisible()
  await expect(page.getByText('The send-back stops at $2.50.')).toBeVisible()
  await expect(page.getByText('Stopped at its budget')).toHaveCount(0)
})

test('a run that stopped at its budget says so, and its work is left to review or discard', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'run-budget-stop')
  await expect(page.getByText('Stopped at its budget of $2.50.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Accept the run' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Discard the run' })).toBeVisible()
  await expect(page.getByRole('list', { name: 'Changed files' })).toBeVisible()
})

test('a send-back goes with the amount in the field', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'run-cost')
  await field(page).fill('0.75')
  await page.getByLabel('What should change?').fill('Also fix the title.')
  await page.getByRole('button', { name: 'Send back' }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toEqual([
    { item: 'q-1', answer: { type: 'reprompt', prompt: 'Also fix the title.', budget_usd: 0.75, presence: 'present' } },
  ])
})
