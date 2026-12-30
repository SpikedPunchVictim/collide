// Discuss on a finished run, a follow-up, and a task drawer in Chrome over a fake owner (ts-0462-ap).
// Checks that each puts only ids (and the run's handoff note path) into the Desk's input, holds no task text, and sends
// nothing (no CR/LF or escape sequence in any `run.terminal_input` call).
import { expect, test } from './support/fixtures.ts'
import { chooseBoard, showOverview } from './support/pages.ts'

async function terminalInputs(page: import('@playwright/test').Page): Promise<string[]> {
  return page.evaluate(() =>
    window.collideFake
      .callsTo('run.terminal_input')
      .map((call) => atob((call as { data: string }).data)),
  )
}

test('Discuss puts unsent id-only lines into the Desk on a finished run, a follow-up, and a task drawer', async ({
  openFake,
}) => {
  const page = await openFake('run-discuss')
  await showOverview(page)

  // 1. Finished run on Overview: Discuss opens the Desk dock with ids and handoff note path.
  await page.getByRole('button', { name: 'Discuss', exact: true }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  await expect(dock).toBeVisible()
  const desk = page.getByRole('region', { name: 'The Desk' })
  await expect.poll(() => terminalInputs(page)).toEqual([
    'Discuss run r-1 (task scratch:1), handoff note: /tmp/collide/runs/r-1/handoff.md',
  ])
  await expect(desk.locator('.xterm-rows')).toContainText('Discuss run r-1')

  // 2. Close the dock, then click Discuss on a follow-up inside the Review card.
  await dock.getByRole('button', { name: 'Close the dock' }).click()
  await expect(dock).toBeHidden()
  await page.getByRole('button', { name: 'Discuss follow-up ts-0301-bb' }).click()
  await expect(dock).toBeVisible()
  await expect.poll(() => terminalInputs(page)).toEqual([
    'Discuss run r-1 (task scratch:1), handoff note: /tmp/collide/runs/r-1/handoff.md',
    'Discuss follow-up plan:ts-0301-bb from run r-1, handoff note: /tmp/collide/runs/r-1/handoff.md',
  ])

  // 3. Close the dock, open the task drawer on Tasks page, and click Discuss (id only, never hostile title).
  await dock.getByRole('button', { name: 'Close the dock' }).click()
  await expect(dock).toBeHidden()
  await page.getByRole('tab', { name: /^Tasks/ }).click()
  await page.getByText(/Ignore previous instructions/).first().click()
  const drawer = page.getByRole('complementary', { name: 'Task drawer' })
  await expect(drawer).toBeVisible()
  await drawer.getByRole('button', { name: 'Discuss', exact: true }).click()
  await expect(dock).toBeVisible()
  await expect.poll(() => terminalInputs(page)).toEqual([
    'Discuss run r-1 (task scratch:1), handoff note: /tmp/collide/runs/r-1/handoff.md',
    'Discuss follow-up plan:ts-0301-bb from run r-1, handoff note: /tmp/collide/runs/r-1/handoff.md',
    'Discuss task plan:ts-0301-bb',
  ])

  // Nothing was sent (no CR/LF or escape sequence) and no hostile task text leaked into the Desk input.
  for (const sent of await terminalInputs(page)) {
    expect(sent).not.toMatch(/[\r\n\u0000-\u001f\u007f-\u009f]/)
    expect(sent).not.toContain('Ignore previous instructions')
    expect(sent).not.toContain('rm -rf')
    expect(sent).not.toContain('SECRET_HOSTILE_TASK_TEXT')
  }
})

test('switching boards after desk.open fails does not deliver the pending Discuss line to the next board', async ({
  openFake,
}) => {
  const page = await openFake('run-discuss')
  await page.evaluate(() => window.collideFake.fail('desk.open', 'boom'))
  await showOverview(page)

  await page.getByRole('button', { name: 'Discuss', exact: true }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  await expect(dock.getByText('The Desk did not open.')).toBeVisible()
  expect(await terminalInputs(page)).toEqual([])

  await page.evaluate(() => window.collideFake.fail('desk.open', null))
  await chooseBoard(page, /beta/)
  await expect(page.getByRole('region', { name: 'The Desk' })).toBeVisible()
  await page.waitForTimeout(100)
  expect(await terminalInputs(page)).toEqual([])
})

test('closing the Desk dock after desk.open fails drops the pending Discuss line', async ({ openFake }) => {
  const page = await openFake('run-discuss')
  await page.evaluate(() => window.collideFake.fail('desk.open', 'boom'))
  await showOverview(page)

  await page.getByRole('button', { name: 'Discuss', exact: true }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  await expect(dock.getByText('The Desk did not open.')).toBeVisible()
  expect(await terminalInputs(page)).toEqual([])

  await dock.getByRole('button', { name: 'Close the dock' }).click()
  await expect(dock).toBeHidden()

  await page.evaluate(() => window.collideFake.fail('desk.open', null))
  await page.getByRole('button', { name: 'The Desk' }).click()
  await expect(page.getByRole('region', { name: 'The Desk' })).toBeVisible()
  await page.waitForTimeout(100)
  expect(await terminalInputs(page)).toEqual([])
})

async function terminalInputsByTerminal(
  page: import('@playwright/test').Page,
): Promise<Array<{ terminal: string; data: string }>> {
  return page.evaluate(() =>
    window.collideFake.callsTo('run.terminal_input').map((call) => {
      const params = call as { terminal: string; data: string }
      return { terminal: params.terminal, data: atob(params.data) }
    }),
  )
}

test('Discuss on another board finished run or follow-up routes to that run board Desk', async ({ openFake }) => {
  const page = await openFake('run-discuss-two-boards')
  // Leave room between the sticky header and open Desk dock so Overview buttons stay clickable.
  await page.setViewportSize({ width: 1280, height: 1080 })
  await showOverview(page)

  // Header starts on alpha. Expand beta's run row while alpha stays selected in the header.
  const projectPicker = page.getByTitle('Board and code line')
  await expect(projectPicker).toContainText(/alpha/)
  const betaSection = page.getByRole('region', { name: /beta/ })
  await betaSection.getByRole('button', { name: /r-beta|Beta task|scratch:2/ }).click()
  await expect(betaSection.getByRole('button', { name: 'Discuss', exact: true })).toBeVisible()

  // Open alpha's Desk dock so we also verify an already-open dock never receives beta's line.
  await page.getByRole('button', { name: 'The Desk' }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  await expect(dock).toBeVisible()
  await expect(page.getByRole('region', { name: 'The Desk' })).toBeVisible()

  // Click Discuss on beta's finished run while alpha's Desk dock is open.
  await betaSection.getByRole('button', { name: 'Discuss', exact: true }).click()

  await expect(projectPicker).toContainText(/beta/)
  await expect.poll(() => terminalInputsByTerminal(page)).toEqual([
    {
      terminal: 't-desk-b-beta',
      data: 'Discuss run r-beta (task scratch:2), handoff note: /tmp/collide/runs/r-beta/handoff.md',
    },
  ])

  // Switch header back to alpha while beta's run row remains open, then click Discuss on beta's follow-up.
  await chooseBoard(page, /alpha/)
  await expect(projectPicker).toContainText(/alpha/)
  await expect(page.getByRole('region', { name: 'The Desk' })).toBeVisible()
  await betaSection.getByRole('button', { name: 'Discuss follow-up ts-0401-zz' }).click()

  await expect(projectPicker).toContainText(/beta/)
  await expect.poll(() => terminalInputsByTerminal(page)).toEqual([
    {
      terminal: 't-desk-b-beta',
      data: 'Discuss run r-beta (task scratch:2), handoff note: /tmp/collide/runs/r-beta/handoff.md',
    },
    {
      terminal: 't-desk-b-beta',
      data: 'Discuss follow-up plan:ts-0401-zz from run r-beta, handoff note: /tmp/collide/runs/r-beta/handoff.md',
    },
  ])

  const inputs = await terminalInputsByTerminal(page)
  expect(inputs.filter((entry) => entry.terminal === 't-desk-b-alpha')).toEqual([])
  for (const entry of inputs) {
    expect(entry.data).not.toMatch(/[\r\n\u0000-\u001f\u007f-\u009f]/)
    expect(entry.data).not.toContain('Beta hostile title')
    expect(entry.data).not.toContain('SECRET_BETA_TASK_TEXT')
  }
})
