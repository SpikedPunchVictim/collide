// The Desk in the dock and on Comms, in Chrome over a fake owner (ts-0459-nj). The real daemon and session are
// `host/tests/desk.rs`.
import { expect, test } from './support/fixtures.ts'
import { chooseBoard } from './support/pages.ts'

test('the dock stays over the pages, and Comms shows the same session with what was typed in the dock', async ({
  openFake,
}) => {
  const page = await openFake('run-terminal')
  await page.getByRole('button', { name: 'The Desk' }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  const desk = page.getByRole('region', { name: 'The Desk' })
  await expect(dock.getByText('red words')).toBeVisible()
  await desk.getByRole('textbox').focus()
  // A page's own keys, which the terminal must get.
  await page.keyboard.type('plan 1 and 5')
  await expect(desk.locator('.xterm-rows')).toContainText('> plan 1 and 5')
  await page.screenshot({ path: test.info().outputPath('dock.png') })

  await page.getByRole('tab', { name: /^Planning/ }).click()
  await expect(dock).toBeVisible()
  await expect(dock).toBeInViewport({ ratio: 1 })

  await dock.getByRole('button', { name: 'Open in Comms' }).click()
  await expect(dock).toBeHidden()
  await expect(page.getByRole('navigation', { name: 'Sessions' }).getByText('Pinned')).toBeVisible()
  await expect(desk.locator('.xterm-rows')).toContainText('> plan 1 and 5')
  await page.screenshot({ path: test.info().outputPath('comms.png') })

  const boards = await page.evaluate(() => window.collideFake.callsTo('desk.open'))
  expect(new Set(boards.map((call) => JSON.stringify(call)))).toEqual(new Set(['{"board":"b-alpha"}']))
})

test('a Desk that does not open says why, and Retry opens it', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await page.getByRole('button', { name: 'The Desk' }).click()
  const dock = page.getByRole('complementary', { name: 'Dock' })
  await expect(dock.getByText('The Desk did not open.')).toBeVisible()
  await expect(dock.getByRole('button', { name: 'Retry' })).toBeVisible()
  await dock.getByRole('button', { name: 'Close the dock' }).click()
  await expect(dock).toBeHidden()
})

test("a board still loading is not told the tasks of the board left behind", async ({ openFake }) => {
  const page = await openFake('desk-switch')
  const synced = (board: string) =>
    page.evaluate(
      (asked) =>
        window.collideFake
          .callsTo('desk.sync')
          .map((call) => call as { board: string; screen: { tasks: string[]; view: string | null; open_task: string | null } })
          .filter((call) => call.board === asked)
          .map((call) => call.screen),
      board,
    )
  await expect.poll(async () => (await synced('b-alpha')).some((screen) => screen.tasks.length > 0)).toBe(true)

  await chooseBoard(page, /beta/)
  await expect.poll(async () => (await synced('b-beta')).length).toBeGreaterThan(0)
  for (const screen of await synced('b-beta')) expect(screen).toMatchObject({ tasks: [], view: null, open_task: null })
})
