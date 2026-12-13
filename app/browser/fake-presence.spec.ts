// "Don't wait for me" on a prompt run in Chrome over a fake owner (ts-0251-fc): the checkbox under the guard mode, off
// by default, the one line that says what it does, and what a launch and a send-back send. What the client called is
// read back from the fake (`window.collideFake`), as `fake-budget.spec.ts` does.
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

const choice = (page: Page) => page.getByRole('checkbox', { name: "Don't wait for me" })
const start = (page: Page) => page.getByRole('button', { name: 'Start the run', exact: true })
const WORDS = 'Asks are refused and the run goes on.'

test('the choice is off by default, says what it does, and the launch sends present', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'two-boards')
  await expect(choice(page)).not.toBeChecked()
  await expect(page.getByText(WORDS)).toBeVisible()
  await page.getByLabel('What should the agent do?').fill('Fix the typo')
  await start(page).click()
  await expect.poll(() => callsTo(page, 'run.start')).toEqual([
    { board: 'b-alpha', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 2.5, presence: 'present' },
  ])
})

test("choosing Don't wait for me makes the start request carry absent", async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'two-boards')
  await choice(page).check()
  await page.getByLabel('What should the agent do?').fill('Fix the typo')
  await start(page).click()
  await expect.poll(() => callsTo(page, 'run.start')).toEqual([
    { board: 'b-alpha', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 2.5, presence: 'absent' },
  ])
})

test('a send-back goes with the choice', async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'run-cost')
  await choice(page).check()
  await page.getByLabel('What should change?').fill('Also fix the title.')
  await page.getByRole('button', { name: 'Send back' }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toEqual([
    { item: 'q-1', answer: { type: 'reprompt', prompt: 'Also fix the title.', budget_usd: 2.5, presence: 'absent' } },
  ])
})
