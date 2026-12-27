import type { Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { openRow, openShut, rowLine, runList as list, runRow as row } from './support/pages.ts'

// The Overview (ts-0540-ov) over the fake owner: two boards with a waiting, a working, a quiet and a failed run, and a
// third with none.
const show = async (page: Page) => {
  await page.keyboard.press('0')
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
}
const project = (page: Page, name: string) => list(page).getByRole('region', { name })

const callsTo = (page: Page, method: string): Promise<unknown[]> =>
  page.evaluate((name) => window.collideFake.callsTo(name), method)

test('every project has its section, with the runs that wait first and a quiet run marked', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  await expect(page.getByText('2 waiting for you · 4 going · 1 may be stuck')).toBeVisible()
  await expect(project(page, 'alpha').locator('[data-row]').first()).toContainText('Fix the typo on the start page')
  await expect(row(page, 'Move the harbor list')).toContainText('May be stuck: no output for')
  await expect(row(page, 'Move the harbor list')).toContainText('Gemini 3 Pro · main')
  await expect(row(page, 'Sort the berths')).toContainText('Claude Sonnet 5.6 · main')
  await expect(project(page, 'gamma')).toContainText('No runs yet.')
  await expect(project(page, 'gone')).toContainText('Its folder was not found.')
})

test('a request is answered here, and the page goes on to what has waited longest', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  await openRow(row(page, 'Fix the typo'))
  await expect(page.getByText('pnpm test')).toBeVisible()
  await page.getByRole('button', { name: 'Allow the request once' }).click()
  await expect(page.getByText('cargo fetch --locked')).toBeVisible()
  await expect(page.getByText('Allowed once. The agent carries on.')).toBeVisible()
  await expect(row(page, 'Sort the berths')).toHaveAttribute('data-row', 'open')
})

test('a finished run is accepted here, from its changes', async ({ openFake }) => {
  const page = await openFake('overview-review')
  await show(page)
  await openRow(row(page, 'Fix the typo'))
  await expect(page.getByRole('button', { name: /src\/a\.ts/ })).toBeVisible()
  await page.getByRole('button', { name: 'Accept the run', exact: true }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toMatchObject([{ item: 'q-review', answer: { type: 'accept' } }])
})

test('a finished run is sent back here', async ({ openFake }) => {
  const page = await openFake('overview-review')
  await show(page)
  await openRow(row(page, 'Fix the typo'))
  await page.getByLabel('What should change?').fill('Also fix the title.')
  await page.getByRole('button', { name: 'Send back' }).click()
  await expect
    .poll(() => callsTo(page, 'queue.answer'))
    .toMatchObject([{ item: 'q-review', answer: { type: 'reprompt', prompt: 'Also fix the title.' } }])
})

test('a finished run is discarded here, on the second press', async ({ openFake }) => {
  const page = await openFake('overview-review')
  await show(page)
  await openRow(row(page, 'Fix the typo'))
  await page.getByRole('button', { name: 'Discard the run' }).click()
  expect(await callsTo(page, 'queue.answer')).toEqual([])
  await page.getByRole('group', { name: 'Confirm discard' }).getByRole('button', { name: /delete/i }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toMatchObject([{ item: 'q-review', answer: { type: 'discard' } }])
})

test('a run the Desk started says so, and an accept it asks for waits for the click', async ({ openFake }) => {
  const page = await openFake('overview-desk')
  await show(page)
  await expect(row(page, 'Fix the typo')).toContainText('From the Desk')
  await expect(page.getByText('From the Desk')).toHaveCount(2)
  await openRow(row(page, 'Fix the typo'))
  await expect(page.getByText('The Desk asks to accept run r-2')).toBeVisible()
  expect(await callsTo(page, 'queue.answer')).toEqual([])
  await page.getByRole('button', { name: 'Confirm the accept' }).click()
  await expect
    .poll(() => callsTo(page, 'queue.answer'))
    .toMatchObject([{ item: 'r-2-accept-asked', answer: { type: 'accept' } }])
})

test('what belongs to no run has a row that opens too', async ({ openFake }) => {
  const page = await openFake('overview-review')
  await show(page)
  await openRow(row(page, 'Confirm: accept proposal'))
  await expect(page.getByRole('heading', { name: 'Needs you', exact: true })).toBeVisible()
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
  await openRow(row(page, 'Sort the berths'))
  await page.getByRole('button', { name: 'Open the task' }).click()
  await expect(page.getByRole('complementary').getByText('Sort the berths').first()).toBeVisible()
  // It follows the run picked.
  await openRow(row(page, 'Fix the typo'))
  await expect(page.getByRole('complementary').getByText('Fix the typo on the start page').first()).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('complementary')).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
})

test('the run is looked at three ways, and the phase picked holds over them', async ({ openFake }) => {
  const page = await openFake('run-calls')
  await show(page)
  const phases = page.getByRole('list', { name: 'Phases' })
  await expect(phases.getByRole('listitem')).toHaveCount(2)
  await expect(page.getByRole('table', { name: 'Time by tool' })).toHaveCount(0)
  await phases.getByRole('button', { name: 'Open the phase' }).last().click()
  await expect(page.getByRole('region', { name: 'Phase digest' })).toContainText('pnpm test')

  await page.getByRole('button', { name: 'Timeline', exact: true }).click()
  await expect(page.getByText('Only the phase review')).toBeVisible()
  const bars = page.getByRole('group', { name: 'Timeline' }).getByRole('button')
  await expect(bars).toHaveCount(1)
  await expect(bars).toHaveText('✕')
  await page.getByRole('button', { name: 'Show the whole run' }).click()
  await expect(bars).toHaveCount(4)
  if (process.env['OV_SHOT']) await page.screenshot({ path: `${process.env['OV_SHOT']}/ovreal-timeline.png`, fullPage: true })

  await page.getByRole('button', { name: 'Tool calls', exact: true }).click()
  await expect(page.getByRole('table', { name: 'Time by tool' })).toBeVisible()
  await expect(page.getByRole('group', { name: 'Timeline' })).toHaveCount(0)

  // A filter holds over the views, and the timeline says so.
  await page.getByRole('region', { name: 'Time breakdown' }).getByRole('combobox').selectOption('Bash')
  await page.getByRole('button', { name: 'Timeline', exact: true }).click()
  await expect(bars).toHaveCount(2)
  await page.getByRole('button', { name: 'Clear filters' }).click()
  await expect(bars).toHaveCount(4)
})

test('a bar of the timeline opens its call in the output', async ({ openFake }) => {
  const page = await openFake('run-calls')
  await show(page)
  await page.getByRole('button', { name: 'Timeline', exact: true }).click()
  await page.getByRole('group', { name: 'Timeline' }).getByRole('button').first().click()
  await expect(page.getByText('implement call c1')).toBeVisible()
})

test('only what an agent works on moves its border, and all keep one time', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  await openRow(row(page, 'Load the rest of the pack'))
  const moving = list(page).locator('.atwork[data-row]')
  await expect(moving).toHaveCount(1)
  await expect(moving).toContainText('Load the rest of the pack')
  const turns = () =>
    page.evaluate(() =>
      document.getAnimations().flatMap((each) =>
        each instanceof CSSAnimation && each.animationName === 'orbit' ? [[each.startTime, each.playState]] : [],
      ),
    )
  // The row, the step in the bar and the phase in the list.
  await expect.poll(turns).toEqual(Array(3).fill([0, 'running']))
  // On the Tasks page its card has it too, in the columns and in the graph.
  await page.keyboard.press('1')
  await expect(page.locator('[data-card].atwork')).toHaveCount(1)
  await expect(page.locator('[data-card].atwork')).toContainText('Load the rest of the pack')
  if (process.env['OV_SHOT']) await page.screenshot({ path: `${process.env['OV_SHOT']}/ovreal-tasks.png` })
})

test('a border is still while the run asks, moves once it is answered, and is still when it is stopped', async ({
  openFake,
}) => {
  const page = await openFake('overview')
  await show(page)
  const asking = row(page, 'Fix the typo')
  await openRow(asking)
  await expect(asking).not.toHaveClass(/atwork/)
  await page.getByRole('button', { name: 'Allow the request once' }).click()
  await expect(asking).toHaveClass(/atwork/)
  await openRow(asking)
  await page.getByRole('button', { name: 'Stop the run' }).click()
  await expect(asking).toHaveClass(/atwork/)
  await page.getByRole('group', { name: 'Stop this run?' }).getByRole('button', { name: 'Stop the run' }).click()
  await expect(asking).not.toHaveClass(/atwork/)
})

test('pause and stop are icons with tooltips; a paused run carries on, and stop asks first', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  const run = list(page).locator('.atwork').first()
  const title = (await run.getAttribute('aria-label'))!
  await rowLine(run).click()
  const mine = row(page, title)
  const pause = page.getByRole('button', { name: 'Pause the run' })
  await pause.hover()
  await expect(page.getByRole('tooltip')).toHaveText('Pause the run')
  await page.mouse.move(0, 0, { steps: 5 })
  await expect(page.getByRole('tooltip')).toHaveCount(0)
  await pause.focus()
  await page.keyboard.press('Tab')
  await expect(page.getByRole('button', { name: 'Stop the run' })).toBeFocused()
  await expect(page.getByRole('tooltip')).toHaveText('Stop the run')

  await pause.click()
  await expect(page.getByText('Pausing once this step ends')).toBeVisible()
  await expect(mine).toContainText('Paused by you')
  await expect(mine).not.toHaveClass(/atwork/)
  await expect(mine).not.toContainText('waiting')
  if (process.env['OV_SHOT']) await page.screenshot({ path: `${process.env['OV_SHOT']}/ov-paused.png` })
  await page.getByRole('button', { name: 'Carry on' }).click()
  await expect(mine).toHaveClass(/atwork/)

  await page.getByRole('button', { name: 'Stop the run' }).click()
  await page.getByRole('button', { name: 'Keep the run' }).click()
  await expect(mine).toHaveClass(/atwork/)
  await page.getByRole('button', { name: 'Stop the run' }).click()
  await page.getByRole('group', { name: 'Stop this run?' }).getByRole('button', { name: 'Stop the run' }).click()
  await expect(mine).toContainText('Stopped')
})

test('with reduced motion the border is a plain colour', async ({ openFake }) => {
  const page = await openFake('overview')
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await show(page)
  const style = await list(page).locator('.atwork').evaluate((row) => {
    const { animationName, backgroundImage } = getComputedStyle(row, '::after')
    return { animationName, backgroundImage }
  })
  expect(style).toEqual({ animationName: 'none', backgroundImage: 'none' })
})

for (const width of [1280, 1000, 800]) {
  test(`nothing is cut off at ${width} wide`, async ({ openFake }) => {
    const page = await openFake('overview')
    await page.setViewportSize({ width, height: 900 })
    await show(page)
    await openRow(row(page, 'Fix the typo'))
    await expect(page.getByText('pnpm test')).toBeVisible()
    expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0)
    if (process.env['OV_SHOT']) await page.screenshot({ path: `${process.env['OV_SHOT']}/ovreal-${width}.png` })
  })
}

test('a row closes and opens again, and the page opens on what has waited longest', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  const open = list(page).locator('[data-row="open"]')
  await expect(open).toContainText('1 waiting')
  await rowLine(open).press('Enter')
  await expect(open).toHaveCount(0)
  await expect(page.getByRole('tab', { name: 'Output' })).toHaveCount(0)
  await openShut(row(page, 'Load the rest of the pack'))
  await expect(open).toHaveCount(1)
  await expect(page.getByRole('tab', { name: 'Workflow' })).toHaveAttribute('aria-selected', 'true')
})

test('one run takes the whole page, and Escape brings the others back', async ({ openFake }) => {
  const page = await openFake('overview')
  await show(page)
  const rows = list(page).locator('[data-row]')
  const all = await rows.count()
  await openRow(row(page, 'Load the rest of the pack'))
  await page.getByRole('button', { name: 'Full view' }).click()
  await expect(rows).toHaveCount(1)
  await expect(rows).toContainText('Load the rest of the pack')
  if (process.env['OV_SHOT']) await page.screenshot({ path: `${process.env['OV_SHOT']}/ovreal-full.png` })
  await page.keyboard.press('Escape')
  await expect(rows).toHaveCount(all)
  await expect(page.getByRole('button', { name: 'Full view' })).toBeVisible()
})
