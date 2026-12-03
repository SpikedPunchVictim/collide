// The guard mode of a prompt run in Chrome over a fake owner (ts-0246-ft): the two-way choice by the "Stop at $" field,
// the line that says what the mode does and the line that says where it came from, and what a launch sends. What the
// client called is read back from the fake (`window.collideFake`), as `fake-budget.spec.ts` does.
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

const choice = (page: Page) => page.getByLabel('Guard')
const start = (page: Page) => page.getByRole('button', { name: 'Start', exact: true })
const CONTAINED = 'Commands run inside the sandbox without asking; reaching a new host asks first.'

test('a board with no value of its own is contained, from the default, and the launch names no mode', async ({
  openFake,
}) => {
  const page = await openLoopPage(openFake, 'guard-boards')
  await expect(choice(page)).toHaveValue('contained')
  await expect(page.getByText(CONTAINED)).toBeVisible()
  await expect(page.getByText('Your default')).toBeVisible()
  await page.getByLabel('What should the agent do?').fill('Fix the typo')
  await start(page).click()
  await expect.poll(() => callsTo(page, 'run.start')).toEqual([
    { board: 'b-alpha', tasks: ['scratch:1'], workflow: 'collide/quick', budget_usd: 2.5, presence: 'present' },
  ])
})

test('choosing Ask everything says every command asks, says it is this launch, and is what the launch sends', async ({
  openFake,
}) => {
  const page = await openLoopPage(openFake, 'guard-boards')
  await choice(page).selectOption('ask_everything')
  await expect(page.getByText('Every command and every edit asks first.')).toBeVisible()
  await expect(page.getByText('This launch')).toBeVisible()
  await page.getByLabel('What should the agent do?').fill('Fix the typo')
  await start(page).click()
  await expect.poll(() => callsTo(page, 'run.start')).toEqual([
    {
      board: 'b-alpha',
      tasks: ['scratch:1'],
      workflow: 'collide/quick',
      budget_usd: 2.5,
      guard_mode: 'ask_everything',
      presence: 'present',
    },
  ])
})

test("a board's own value is shown for that board, with its source", async ({ openFake }) => {
  const page = await openLoopPage(openFake, 'guard-boards')
  await page.getByRole('combobox', { name: 'Repository' }).selectOption('b-beta')
  await expect(choice(page)).toHaveValue('ask_everything')
  await expect(page.getByText('This board')).toBeVisible()
  await expect.poll(() => callsTo(page, 'run.guard')).toEqual([{ board: 'b-alpha' }, { board: 'b-beta' }])
})
