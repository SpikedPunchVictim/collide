// "Describe what to show" over the real shell, the real daemon and fake Claude (ts-0206-nf): the box in the filter bar
// starts an ask scoped to the Tasks page's view, fake Claude calls the endpoint's tools, and the window answers them.
// The agent first asks for groups, which a Describe ask refuses and draws nothing for, then sets a view, and ends with
// words about what a view cannot express. The chips are in the bar, with the expression and the count. Nothing
// launches a real agent. The recordings wait for the request on stdin first, as a real ask does, and write no file.
import { dirname } from 'node:path'
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { WITHIN, fill, openBoard } from './support/octo-board.ts'
import type { Plan } from './support/world.ts'

const lines = (steps: readonly object[]) =>
  `${['{"wait_eof":true}', ...steps.map((step) => JSON.stringify(step))].join('\n')}\n`

const planOf = (steps: readonly object[]): Plan => ({ first: lines(steps), path: [dirname(process.execPath)] })

const WORDS = 'A view cannot compare with the rest of the corpus. The nearest is the ready tasks.'

const RECORDING = planOf([
  { init: true },
  { tools_call: { name: 'query', arguments: { subject: 'tasks' } } },
  {
    tools_call: {
      name: 'show_groups',
      arguments: {
        surface: 'tasks',
        title: 'Groups',
        groups: [{ name: 'Parser', ids: ['plan:ts-0001-aa'], reason: 'it is the parser' }],
      },
    },
  },
  {
    tools_call: {
      name: 'set_view',
      arguments: { surface: 'tasks', title: 'Ready tasks', filter: { status: ['ready'] } },
    },
  },
  { assistant: WORDS },
  { result: { text: WORDS } },
])

async function describe(page: Page) {
  const bar = page.getByRole('region', { name: 'Filters' })
  await bar.getByRole('textbox', { name: 'Describe what to show' }).fill('ready tasks, compared with the rest')
  await bar.getByRole('button', { name: 'Show the tasks' }).click()
  return bar
}

test('a request becomes chips, the expression and the count, with the statement beside the nearest view', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(RECORDING)
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible({ timeout: WITHIN })

  const bar = await describe(page)

  // The view the agent set shows as a chip of the bar, in the group of words.
  const words = bar.getByRole('group', { name: 'From your words' })
  await expect(words.getByRole('button', { name: 'Status: ready. Remove this filter' })).toBeVisible({ timeout: WITHIN })
  await expect(page.getByRole('button', { name: /Write the parser/ })).toBeVisible()
  await expect(page.getByRole('button', { name: /Design the board/ })).toHaveCount(0)
  // The expression is under Advanced, and the count is in the bar and on the chip.
  await bar.getByText('Advanced: this view as an expression').click()
  await expect(bar.locator('code')).toContainText('status in ["ready"]')
  await expect(bar).toContainText(/Showing \d+ of [\d,]+ tasks/)
  const chip = page.getByRole('region', { name: 'What the ask changed' })
  await expect(chip).toContainText('set_view: tasks filter status in ["ready"]')
  await expect(chip).toContainText(/\d+ of \d+ tasks/)
  // What a view cannot say is the agent's own words, unverified, beside the view it set.
  await expect(chip).toContainText("The agent's words, unverified")
  await expect(chip).toContainText(WORDS)
  await expect(chip).toContainText('ready tasks, compared with the rest')
  // The groups it asked for were refused, so no lens is drawn and no chip stands for them.
  await expect(page.getByRole('region', { name: 'Lens', exact: true })).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'What the ask changed' })).toHaveCount(1)
  // The ask did not touch the Ask box's failure dot: it succeeded.
  await expect(page.getByRole('img', { name: 'The last ask failed' })).toHaveCount(0)

  // Keep: the chip goes and the filters stay.
  await chip.getByRole('button', { name: 'Keep the view' }).click()
  await expect(chip).toHaveCount(0)
  await expect(words.getByRole('button', { name: 'Status: ready. Remove this filter' })).toBeVisible()
  await expect(page.getByRole('button', { name: /Design the board/ })).toHaveCount(0)
})

test('Undo takes the described view back, and the bar is as it was', async ({ startWorld, openPage }) => {
  const world = await startWorld(RECORDING)
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible({ timeout: WITHIN })

  const bar = await describe(page)
  const chip = page.getByRole('region', { name: 'What the ask changed' })
  await expect(chip).toBeVisible({ timeout: WITHIN })
  await chip.getByRole('button', { name: 'Undo the view' }).click()
  await expect(chip).toHaveCount(0)
  await expect(bar.getByRole('group', { name: 'From your words' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible()
})
