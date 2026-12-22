// The guard mode of a prompt run in Chrome over a fake owner (ts-0246-ft): the two-way choice by the "Stop at $" field,
// the line that says what the mode does and the line that says where it came from, and what a launch sends. What the
// client called is read back from the fake (`window.collideFake`), as `fake-budget.spec.ts` does.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { chooseBoard, openQuickPrompt } from './support/pages.ts'

function callsTo(page: Page, method: string): Promise<unknown[]> {
  return page.evaluate((name) => window.collideFake.callsTo(name), method)
}

async function openPrompt(openFake: (world: string) => Promise<Page>, world: string) {
  const page = await openFake(world)
  await openQuickPrompt(page)
  return page
}

const choice = (page: Page) => page.getByLabel('Guard')
const start = (page: Page) => page.getByRole('button', { name: 'Start the run', exact: true })
const CONTAINED = 'Commands run inside the sandbox without asking; reaching a new host asks first.'

test('a board with no value of its own is contained, from the default, and the launch names no mode', async ({
  openFake,
}) => {
  const page = await openPrompt(openFake, 'guard-boards')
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
  const page = await openPrompt(openFake, 'guard-boards')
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
  const page = await openPrompt(openFake, 'guard-boards')
  await chooseBoard(page, /beta/)
  await openQuickPrompt(page)
  await expect(choice(page)).toHaveValue('ask_everything')
  await expect(page.getByText('This board', { exact: true })).toBeVisible()
  // The board menu reads the boards again as it opens, and the guard of the board shown with them.
  await expect
    .poll(() => callsTo(page, 'run.guard'))
    .toEqual([{ board: 'b-alpha' }, { board: 'b-alpha' }, { board: 'b-beta' }])
})

const HEADING = 'From your own Claude settings'
const flagLines = (page: Page) => page.getByRole('list', { name: HEADING }).getByRole('listitem')

test("the person's own Claude settings are listed under the mode, one line each, names as code", async ({
  openFake,
}) => {
  const page = await openPrompt(openFake, 'guard-flags')
  await expect(page.getByText(HEADING)).toBeVisible()
  await expect(flagLines(page)).toHaveText([
    'Your allow rule Bash(git:*): in Contained, it changes nothing.',
    'Your hook <b>lint</b>.sh runs before each command. The fence holds.',
  ])
  await expect(flagLines(page).first().locator('code')).toHaveText('Bash(git:*)')
  // The name is the person's own text: it is shown as written, and no element came of it.
  await expect(flagLines(page).nth(1).locator('code')).toHaveText('<b>lint</b>.sh')
  await expect(flagLines(page).nth(1).locator('b')).toHaveCount(0)
})

test('switching the mode asks again with it, and the lines are those of the new mode', async ({ openFake }) => {
  const page = await openPrompt(openFake, 'guard-flags')
  await choice(page).selectOption('ask_everything')
  await expect(flagLines(page)).toHaveText([
    'Your allow rule Bash(git:*) lets those commands run unasked.',
    'Your hook <b>lint</b>.sh can let a command through before Collide asks.',
    'Your settings set MY_API_KEY. Collide blanks it.',
  ])
  await expect.poll(() => callsTo(page, 'run.guard')).toEqual([
    { board: 'b-alpha' },
    { board: 'b-alpha', guard_mode: 'ask_everything' },
  ])
  await choice(page).selectOption('contained')
  await expect(flagLines(page)).toHaveCount(2)
  await expect(flagLines(page).first()).toContainText('in Contained')
})

test('a board whose settings flag nothing shows no block', async ({ openFake }) => {
  const page = await openPrompt(openFake, 'guard-flags')
  await expect(page.getByText(HEADING)).toBeVisible()
  await chooseBoard(page, /beta/)
  await openQuickPrompt(page)
  await expect(page.getByText(HEADING)).toHaveCount(0)
})
