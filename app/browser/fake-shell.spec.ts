// The window's frame in Chrome over a fake owner (ts-0179-ke): no Tauri and no daemon. The page plays a scripted world
// (`test/support/worlds.ts`), and what the client called is read back from the fake (`window.collideFake`), never from
// the page. The page is driven by the roles and names it was built with.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { openQuickPrompt } from './support/pages.ts'

const TABS = [
  ['Tasks', 'the whole board'],
  ['Planning', 'what to build next'],
  ['Comms', 'sessions with an agent'],
] as const

/** The methods the client called so far, in order. */
function calls(page: Page): Promise<string[]> {
  return page.evaluate(() => window.collideFake.calls())
}

function tab(page: Page, name: string) {
  return page.getByRole('tab', { name: new RegExp(`^${name}`) })
}

/** The board menu's button, which names the board and its default line. */
function boardButton(page: Page, name: string | RegExp) {
  return page.getByRole('button', { name })
}

function boardMenu(page: Page) {
  return page.getByRole('dialog', { name: 'Open boards' })
}

async function openBoardMenu(page: Page) {
  await page.getByRole('button', { name: /alpha|beta|gamma|^Boards/ }).click()
  await expect(boardMenu(page)).toBeVisible()
}

// ---- the tabs -------------------------------------------------------------------------------------------------------

test('the window shows the three tabs with their subtitles, in order', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await expect(page.getByRole('tab')).toHaveCount(3)
  for (const [index, [name, subtitle]] of TABS.entries()) {
    const shown = page.getByRole('tab').nth(index)
    await expect(shown).toContainText(name)
    await expect(shown.locator('small')).toHaveText(subtitle)
  }
  await expect(tab(page, 'Tasks')).toHaveAttribute('aria-selected', 'true')
})

test('keys 1, 4 and 5 switch the tabs, and 0, 2 and 3 show the Overview', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await expect(tab(page, 'Tasks')).toHaveAttribute('aria-selected', 'true')
  for (const [key, name] of [['5', 'Comms'], ['4', 'Planning'], ['1', 'Tasks']] as const) {
    for (const overview of ['0', '2', '3']) {
      await page.keyboard.press(overview)
      await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
      await expect(page.getByRole('tab', { selected: true })).toHaveCount(0)
    }
    await page.keyboard.press(key)
    await expect(tab(page, name)).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByRole('tab', { selected: true })).toHaveCount(1)
  }
})

test('a key typed into a text box does not switch the tab', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await openBoardMenu(page)
  const folder = page.getByLabel('Folder path')
  await folder.click()
  await page.keyboard.type('345')
  await expect(folder).toHaveValue('345')
  await expect(tab(page, 'Tasks')).toHaveAttribute('aria-selected', 'true')
  // The same keys, with nothing typed into, do switch it.
  await page.keyboard.press('Escape')
  await expect(boardMenu(page)).toHaveCount(0)
  await page.keyboard.press('4')
  await expect(tab(page, 'Planning')).toHaveAttribute('aria-selected', 'true')
})

test('with nothing waiting the Overview says so, and Comms says what arrives and in which stage', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await page.keyboard.press('3')
  await expect(page.getByText('Nothing needs you', { exact: false }).first()).toBeVisible()
  await page.keyboard.press('5')
  await expect(page.getByText(/Sessions with an agent that are not a task or a plan/)).toBeVisible()
  await expect(page.getByText(/It arrives in Stage 9b/)).toBeVisible()
})

test('Tasks shows the board, and Planning the plan', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await expect(page.getByRole('region', { name: 'Tasks' })).toBeVisible()
  await page.keyboard.press('4')
  await expect(page.getByRole('region', { name: 'Planning' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Planning', level: 1 })).toBeVisible()
})

test('the Overview with no run says how to start one, and showing it calls nothing', async ({ openFake }) => {
  const page = await openFake('two-boards')
  // The first load is done once the board menu names a board and the Tasks page has read it.
  await expect(boardButton(page, /alpha/)).toBeVisible()
  await expect(page.getByRole('region', { name: 'Tasks' })).toBeVisible()
  const before = await calls(page)
  await page.keyboard.press('2')
  await expect(page.getByText(/^Nothing has run yet/)).toBeVisible()
  await expect(page.getByRole('button', { name: 'New quick prompt' }).first()).toBeVisible()
  expect(await calls(page)).toEqual(before)
})

// ---- the top bar ----------------------------------------------------------------------------------------------------

test('the board menu lists every board with its default line, and switching stops nothing', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await expect(boardButton(page, /alpha/)).toContainText('main')
  // The Tasks page has read the board, so what it reads later is what switching causes.
  await expect(page.getByRole('region', { name: 'Tasks' })).toBeVisible()

  await openBoardMenu(page)
  await expect(boardMenu(page).getByRole('button', { name: /alpha/ })).toContainText('line main')
  await expect(boardMenu(page).getByRole('button', { name: /alpha/ })).toHaveAttribute('aria-current', 'true')
  await expect(boardMenu(page).getByRole('button', { name: /beta/ })).toContainText('line develop')
  await expect(boardMenu(page)).toContainText('Open a folder…')

  const before = await calls(page)
  await boardMenu(page).getByRole('button', { name: /beta/ }).click()
  await expect(boardMenu(page)).toHaveCount(0)
  await expect(boardButton(page, /beta/)).toContainText('develop')
  await expect(page.getByRole('region', { name: 'Tasks' })).toBeVisible()
  // Switching is the window's own: the pick is told to the daemon (ts-0218-sc) and the Tasks page reads the other
  // board, the view menu's snapshots of that board are read (ts-0204-ea), the launch's guard mode of that board is read
  // (ts-0246-ft), nothing else is sent, and in particular no stop or cancel.
  const after = await calls(page)
  expect(after.slice(0, before.length)).toEqual(before)
  expect(after.slice(before.length).sort()).toEqual([
    'board.pick',
    'run.guard',
    'task.list',
    'task.snapshots',
    'task.views',
  ])
  expect(after.filter((method) => /stop|cancel/.test(method))).toEqual([])
})

test('a folder typed into the board menu is looked at first: a refused one says why, and an open one opens', async ({
  openFake,
}) => {
  const page = await openFake('two-boards')
  await openBoardMenu(page)
  await page.getByLabel('Folder path').fill('/work/nowhere')
  await page.getByRole('button', { name: 'Open folder' }).click()
  await expect(boardMenu(page)).toHaveCount(0)
  const first = page.getByLabel('Open a folder', { exact: true })
  await expect(first).toContainText('Not a git repository')
  await expect(first.getByRole('button', { name: 'Open the board' })).toBeDisabled()
  expect(await calls(page)).not.toContain('board.open')

  await openBoardMenu(page)
  await page.getByLabel('Folder path').fill('/work/gamma')
  await page.getByRole('button', { name: 'Open folder' }).click()
  await first.getByRole('button', { name: 'Open the board' }).click()
  await expect(first).toHaveCount(0)
  await expect(boardButton(page, /gamma/)).toContainText('main')
  expect((await calls(page)).filter((method) => method === 'board.open')).toHaveLength(1)
})

test('with no board open, the board menu says Boards', async ({ openFake }) => {
  const page = await openFake('no-boards')
  await expect(page.getByRole('button', { name: /^Boards/ })).toBeVisible()
  await expect(tab(page, 'Tasks')).toHaveAttribute('aria-selected', 'true')
})

test('Settings opens its page, Back to the board returns, and a tab key leaves it', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await page.getByRole('button', { name: 'Settings' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await expect(page.getByRole('tab', { name: 'General' })).toHaveAttribute('aria-selected', 'true')
  await expect(tab(page, 'Tasks')).not.toHaveAttribute('aria-selected', 'true')
  await page.getByRole('button', { name: 'Back to the board' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toHaveCount(0)
  await expect(tab(page, 'Tasks')).toHaveAttribute('aria-selected', 'true')
  await page.getByRole('button', { name: 'Settings' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await page.keyboard.press('1')
  await expect(page.getByRole('heading', { name: 'Settings' })).toHaveCount(0)
  await expect(tab(page, 'Tasks')).toHaveAttribute('aria-selected', 'true')
})

// ---- opening a board while Settings is open (ts-0241-so) ----------------------------------------------------------

test('a folder opened from the board menu while Settings is open shows its first-run page, with no tab click', async ({
  openFake,
}) => {
  const page = await openFake('two-boards')
  await page.getByRole('button', { name: 'Settings' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await openBoardMenu(page)
  await page.getByLabel('Folder path').fill('/work/gamma')
  await page.getByRole('button', { name: 'Open folder' }).click()
  await expect(page.getByLabel('Open a folder', { exact: true })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Settings' })).toHaveCount(0)
  await expect(tab(page, 'Tasks')).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('button', { name: 'Settings' })).toHaveAttribute('aria-pressed', 'false')
})

test('a folder that is not a repository, opened while Settings is open, shows why on the first-run page', async ({
  openFake,
}) => {
  const page = await openFake('two-boards')
  await page.getByRole('button', { name: 'Settings' }).click()
  await openBoardMenu(page)
  await page.getByLabel('Folder path').fill('/work/nowhere')
  await page.getByRole('button', { name: 'Open folder' }).click()
  const first = page.getByLabel('Open a folder', { exact: true })
  await expect(first).toContainText('Not a git repository')
  await expect(page.getByRole('heading', { name: 'Settings' })).toHaveCount(0)
})

test('a board chosen from the board menu while Settings is open shows that board, with no tab click', async ({
  openFake,
}) => {
  const page = await openFake('two-boards')
  await page.getByRole('button', { name: 'Settings' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await openBoardMenu(page)
  await boardMenu(page).getByRole('button', { name: /beta/ }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toHaveCount(0)
  await expect(tab(page, 'Tasks')).toHaveAttribute('aria-selected', 'true')
  await expect(boardButton(page, /beta/)).toBeVisible()
  await expect(page.getByRole('region', { name: 'Tasks' })).toBeVisible()
})

// ---- the board of a prompt ------------------------------------------------------------------------------------------

test('the board chosen in the menu is the board a quick prompt runs on', async ({ openFake }) => {
  const page = await openFake('two-boards')
  await openBoardMenu(page)
  await boardMenu(page).getByRole('button', { name: /beta/ }).click()
  await openQuickPrompt(page)
  await page.getByLabel('What should the agent do?').fill('Fix the typo')
  await page.getByRole('button', { name: 'Start the run', exact: true }).click()
  await expect
    .poll(() => page.evaluate(() => window.collideFake.callsTo('run.start')))
    .toEqual([expect.objectContaining({ board: 'b-beta' })])
})
