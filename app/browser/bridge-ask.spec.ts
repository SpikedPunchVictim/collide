// One ask over the real shell, the real daemon and fake Claude (ts-0203-xn): the page starts it with the board it
// shows, the daemon launches fake Claude, which calls the endpoint's tools, and the page answers them as it does an
// external client's. Nothing launches a real agent. The recordings wait for the request on stdin first, as a real ask
// does, and write no file: the repository is the Tasks page's own (`support/octo-board.ts`).
import { dirname } from 'node:path'
import { expect, test } from './support/fixtures.ts'
import { WITHIN, fill, openBoard } from './support/octo-board.ts'
import type { Plan } from './support/world.ts'

const lines = (steps: readonly object[]) =>
  `${['{"wait_eof":true}', ...steps.map((step) => JSON.stringify(step))].join('\n')}\n`

const planOf = (steps: readonly object[]): Plan => ({ first: lines(steps), path: [dirname(process.execPath)] })

const QUERY = { tools_call: { name: 'query', arguments: { subject: 'tasks' } } }

test('launches the configured agent, relays its tool calls and the end, and the change is credited to it', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(
    planOf([
      { init: true },
      QUERY,
      {
        tools_call: {
          name: 'set_view',
          arguments: { surface: 'tasks', title: 'Ready only', filter: { status: ['ready'] } },
        },
      },
      { assistant: 'Showing the ready tasks.' },
      { result: { text: 'Showing the ready tasks.' } },
    ]),
  )
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible({ timeout: WITHIN })

  await page.getByRole('button', { name: 'Ask an agent', exact: true }).click()
  const box = page.getByRole('dialog', { name: 'Ask an agent' })
  // The agent is the one the settings name, and it is named in the box.
  await expect(box).toContainText('claude-haiku')
  await box.getByLabel('Ask', { exact: true }).fill('show only the ready tasks')
  await box.getByRole('button', { name: 'Ask the agent', exact: true }).click()

  // The ask succeeded, so the box closes; the Tasks page is narrowed and the chip says what changed and who did it.
  await expect(box).toHaveCount(0, { timeout: WITHIN })
  const chip = page.getByRole('region', { name: 'What the ask changed' })
  await expect(chip).toBeVisible({ timeout: WITHIN })
  await expect(chip).toContainText('set_view: tasks filter status in ["ready"]')
  await expect(chip).toContainText('Ready only')
  await expect(chip).toContainText('Showing the ready tasks.')
  await expect(chip).toContainText("The agent's words, unverified")
  await expect(chip).toContainText('claude-haiku')
  await expect(chip).toContainText('show only the ready tasks')
  await expect(page.getByRole('button', { name: /Write the parser/ })).toBeVisible()
  await expect(page.getByRole('button', { name: /Design the board/ })).toHaveCount(0)

  // Undo takes the change back, and the chip goes with it.
  await chip.getByRole('button', { name: 'Undo the view' }).click()
  await expect(chip).toHaveCount(0)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible()
})

test('reports an agent that read but changed nothing, with its words and the box left open', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(
    planOf([
      { init: true },
      QUERY,
      { assistant: 'There is nothing to show for that.' },
      { result: { text: 'There is nothing to show for that.' } },
    ]),
  )
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible({ timeout: WITHIN })

  await page.getByRole('button', { name: 'Ask an agent', exact: true }).click()
  const box = page.getByRole('dialog', { name: 'Ask an agent' })
  await box.getByLabel('Ask', { exact: true }).fill('show nothing in particular')
  await box.getByRole('button', { name: 'Ask the agent', exact: true }).click()

  const failure = box.getByRole('status')
  await expect(failure).toContainText(
    'the agent finished without changing the screen (1 tool call, none changed anything)',
    { timeout: WITHIN },
  )
  await expect(box).toContainText('There is nothing to show for that.')
  await expect(box).toContainText("The agent's words, unverified")
  await expect(box.getByRole('list', { name: 'What the agent did' })).toContainText('query tasks:')
  await expect(page.getByRole('region', { name: 'What the ask changed' })).toHaveCount(0)
})

test('reports an ask the agent failed, in the words of the daemon', async ({ startWorld, openPage }) => {
  const world = await startWorld(
    planOf([
      { init: true },
      { result: { is_error: true, api_error_status: 500, text: 'the API said it failed' } },
      { wait_eof: true },
      { exit: 1 },
    ]),
  )
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible({ timeout: WITHIN })

  await page.getByRole('button', { name: 'Ask an agent', exact: true }).click()
  const box = page.getByRole('dialog', { name: 'Ask an agent' })
  await box.getByLabel('Ask', { exact: true }).fill('anything')
  await box.getByRole('button', { name: 'Ask the agent', exact: true }).click()
  await expect(box.getByRole('status')).toContainText('agent error:', { timeout: WITHIN })
})
