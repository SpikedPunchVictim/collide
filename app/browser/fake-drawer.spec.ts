// The task drawer in Chrome over a fake owner (ts-0184-hv): what a card opens, the folds that hold for the next task,
// the width the person drags, steps with the arrow keys and resets with a double-click, a link that opens its task,
// Escape, and the daemon's events. The page plays a scripted world (`test/support/worlds.ts`, `tasks-drawer`); what is
// on the page is read by role and name, as a person reads it.
import { type Locator, type Page } from '@playwright/test'
import { ELSEWHERE, PWNED } from '../test/support/hostile.ts'
import { onDay } from './support/day.ts'
import { expect, test } from './support/fixtures.ts'

const WORLD = 'tasks-drawer'

/** The card of a task on the board. A link in the drawer has the same words, so it is found by what a card is. */
function card(page: Page, title: string) {
  return page.locator('[data-card]', { hasText: title })
}

function drawerOf(page: Page) {
  return page.getByRole('complementary', { name: 'Task drawer' })
}

function edgeOf(page: Page) {
  return page.getByRole('separator', { name: 'Task drawer width' })
}

/** The drawer's width, which the person sets. The edge is beside it, so it is not in this. */
async function widthOf(drawer: Locator): Promise<number> {
  const box = await drawer.boundingBox()
  return Math.round(box!.width)
}

/** It slides in when it opens, so it is measured once it is still. */
async function still(drawer: Locator) {
  await drawer
    .locator('xpath=..')
    .evaluate((box) => Promise.all(box.getAnimations().map((each) => each.finished)).then(() => undefined))
}

async function open(openFake: (world: string) => Promise<Page>, title = 'Design the board') {
  const page = await openFake(WORLD)
  await card(page, title).click()
  await expect(drawerOf(page).getByRole('heading', { level: 2, name: title })).toBeVisible()
  await still(drawerOf(page))
  return page
}

/** Drags the edge by `by` px, to the left when negative. The edge is held where it is grabbed. */
async function drag(page: Page, by: number) {
  const box = (await edgeOf(page).boundingBox())!
  const x = box.x + box.width / 2
  const y = box.y + 40
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x + by / 2, y, { steps: 4 })
  await page.mouse.move(x + by, y, { steps: 4 })
  await page.mouse.up()
}

function partBar(drawer: Locator, name: string) {
  return drawer.getByRole('button', { name, exact: true })
}

test('a card opens the drawer with its parts in order, and Close shuts it', async ({ openFake }) => {
  const page = await open(openFake)
  const drawer = drawerOf(page)
  await expect(drawer.getByRole('heading', { level: 3 })).toHaveText([
    /^Description/,
    /^Waits on/,
    /^Unblocks/,
    /^Part of/,
    /^Changes/,
    /^In each copy of the project/,
    /^Details for engineers/,
  ])
  await expect(drawer).toContainText('Read only. Edit the file, or ask an agent; the board follows it.')
  await expect(drawer).toContainText('Draw the board.')
  await expect(card(page, 'Design the board')).toHaveAttribute('aria-current', 'true')
  const close = drawer.getByRole('button', { name: 'Close the task drawer', exact: true })
  await expect(close).toHaveText('Close')
  await expect(close).toHaveAttribute('aria-label', 'Close the task drawer')
  await close.click()
  await expect(drawer).toHaveCount(0)
  await expect(card(page, 'Design the board')).toBeFocused()
})

test('a scratch task has no Waits on or Unblocks, and a tracker task shows its fields by their words', async ({
  openFake,
}) => {
  const page = await open(openFake, 'Try the thing')
  const drawer = drawerOf(page)
  await expect(drawer).toContainText('Read only. Change it in scratch.')
  await expect(partBar(drawer, 'Waits on')).toHaveCount(0)
  await expect(partBar(drawer, 'Unblocks')).toHaveCount(0)

  await card(page, 'Fix the login').click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Fix the login' })).toBeVisible()
  await expect(drawer).toContainText('Priority level')
  await expect(drawer).toContainText('Story points')
  await expect(drawer.getByText('not set')).toHaveCount(2)
})

test('Escape closes the drawer, and the link window takes its own Escape first', async ({ openFake }) => {
  const page = await open(openFake, 'A hostile body')
  const drawer = drawerOf(page)
  await drawer.getByRole('button', { name: 'the docs' }).click()
  const asking = page.getByRole('dialog', { name: 'Open this link in your browser?' })
  await expect(asking).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(asking).toHaveCount(0)
  await expect(drawer).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(drawer).toHaveCount(0)
})

test('a fold holds for the next task and for a reload, and Details for engineers starts folded', async ({
  openFake,
}) => {
  const page = await open(openFake)
  const drawer = drawerOf(page)
  await expect(partBar(drawer, 'Details for engineers')).toHaveAttribute('aria-expanded', 'false')
  await expect(partBar(drawer, 'Description')).toHaveAttribute('aria-expanded', 'true')
  await expect(drawer.getByText('Draw the board.')).toBeVisible()

  await partBar(drawer, 'Description').click()
  await expect(partBar(drawer, 'Description')).toHaveAttribute('aria-expanded', 'false')
  await expect(drawer.getByText('Draw the board.')).toHaveCount(0)
  await partBar(drawer, 'Details for engineers').click()
  await expect(drawer.getByText('Source', { exact: true })).toBeVisible()

  await card(page, 'Build the Tasks page').click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Build the Tasks page' })).toBeVisible()
  await expect(partBar(drawer, 'Description')).toHaveAttribute('aria-expanded', 'false')
  await expect(drawer.getByText('Build it.')).toHaveCount(0)
  await expect(partBar(drawer, 'Details for engineers')).toHaveAttribute('aria-expanded', 'true')

  await page.reload()
  await card(page, 'Build the Tasks page').click()
  await expect(partBar(drawer, 'Description')).toHaveAttribute('aria-expanded', 'false')
  await expect(partBar(drawer, 'Details for engineers')).toHaveAttribute('aria-expanded', 'true')
  await expect(partBar(drawer, 'Waits on')).toHaveAttribute('aria-expanded', 'true')
})

test('a link in Waits on opens that task in the drawer', async ({ openFake }) => {
  const page = await open(openFake, 'Build the Tasks page')
  const drawer = drawerOf(page)
  await drawer.getByRole('button', { name: /Design the board/ }).click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Design the board' })).toBeVisible()
  await expect(card(page, 'Design the board')).toHaveAttribute('aria-current', 'true')
  await expect(card(page, 'Build the Tasks page')).toHaveAttribute('aria-current', 'false')
  // Its own Waits on leads on, and Unblocks leads back.
  await drawer.getByRole('button', { name: /Write the parser/ }).click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Write the parser' })).toBeVisible()
  await expect(drawer).toContainText('Nothing. It can start.')
  // The path has the back arrow of the same words, so the row is found by what it opens.
  await drawer.locator('[data-open="plan:ts-0002-bb"]').click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Design the board' })).toBeVisible()
})

test('a collided id shows both copies and no "differs from main"', async ({ openFake }) => {
  const page = await open(openFake, 'Same id, one place')
  const drawer = drawerOf(page)
  await expect(drawer).toContainText('Same id, another task')
  await expect(drawer).toContainText('Same id, another place')
  await expect(drawer).toContainText('b/ts-0009-ii.md')
  await expect(drawer).toContainText('shown on the board')
  await expect(drawer).not.toContainText('differs from main')
})

test('a task whose copies differ says which copy and how', async ({ openFake }) => {
  const page = await open(openFake, 'Review the wire')
  const drawer = drawerOf(page)
  await expect(drawer).toContainText('Run r-121')
  await expect(drawer).toContainText('differs from main')
  await expect(drawer).toContainText('same as main')
})

test('the edge is dragged, and the width holds for the next task and for a reload', async ({ openFake }) => {
  const page = await open(openFake)
  const drawer = drawerOf(page)
  const edge = edgeOf(page)
  expect(await widthOf(drawer)).toBe(460)
  await expect(edge).toHaveAttribute('aria-valuenow', '460')
  await expect(edge).toHaveAttribute('aria-valuemin', '360')

  await drag(page, -100)
  expect(await widthOf(drawer)).toBe(560)
  await expect(edge).toHaveAttribute('aria-valuenow', '560')
  await drag(page, 40)
  expect(await widthOf(drawer)).toBe(520)

  await card(page, 'Build the Tasks page').click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Build the Tasks page' })).toBeVisible()
  expect(await widthOf(drawer)).toBe(520)

  await page.reload()
  await card(page, 'Build the Tasks page').click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Build the Tasks page' })).toBeVisible()
  expect(await widthOf(drawer)).toBe(520)
})

test('the drawer stays between 360 px and 70% of the window', async ({ openFake }) => {
  const page = await open(openFake)
  const drawer = drawerOf(page)
  const room = page.viewportSize()!.width
  await drag(page, -2000)
  expect(await widthOf(drawer)).toBe(Math.round(room * 0.7))
  await expect(edgeOf(page)).toHaveAttribute('aria-valuemax', String(Math.round(room * 0.7)))
  await drag(page, 2000)
  expect(await widthOf(drawer)).toBe(360)
  // Held by the keys too.
  const edge = edgeOf(page)
  await edge.focus()
  await page.keyboard.press('ArrowRight')
  expect(await widthOf(drawer)).toBe(360)
  for (let times = 0; times < 20; times += 1) await page.keyboard.press('Shift+ArrowLeft')
  expect(await widthOf(drawer)).toBe(Math.round(room * 0.7))
})

test('the arrow keys on the edge move it by 40 px, or 120 px with Shift, and a double-click resets it', async ({
  openFake,
}) => {
  const page = await open(openFake)
  const drawer = drawerOf(page)
  const edge = edgeOf(page)
  await edge.focus()
  await page.keyboard.press('ArrowLeft')
  expect(await widthOf(drawer)).toBe(500)
  await page.keyboard.press('ArrowLeft')
  expect(await widthOf(drawer)).toBe(540)
  await page.keyboard.press('ArrowRight')
  expect(await widthOf(drawer)).toBe(500)
  await page.keyboard.press('Shift+ArrowLeft')
  expect(await widthOf(drawer)).toBe(620)
  await page.keyboard.press('Shift+ArrowRight')
  expect(await widthOf(drawer)).toBe(500)
  // Other keys do nothing to it.
  await page.keyboard.press('ArrowUp')
  expect(await widthOf(drawer)).toBe(500)

  await edge.dblclick()
  expect(await widthOf(drawer)).toBe(460)
  await expect(edge).toHaveAttribute('aria-valuenow', '460')
  // A reset is kept too.
  await page.reload()
  await card(page, 'Design the board').click()
  expect(await widthOf(drawer)).toBe(460)
})

test('the drawer lies over the board at every width, and the board does not move', async ({ openFake }) => {
  const page = await openFake(WORLD)
  const first = card(page, 'Design the board')
  const before = await first.boundingBox()
  await first.click()
  const drawer = drawerOf(page)
  await still(drawer)
  const wrap = drawer.locator('xpath=..')
  await expect(wrap).toHaveCSS('position', 'fixed')
  expect(await first.boundingBox()).toEqual(before)
  await page.setViewportSize({ width: 800, height: 700 })
  await expect(wrap).toHaveCSS('position', 'fixed')
  const box = (await drawer.boundingBox())!
  expect(Math.round(box.x + box.width)).toBe(800)
  expect(Math.round(box.width)).toBeLessThanOrEqual(460)
  // It fills the window's height, whatever the task's length, so its own parts scroll and the last is in reach.
  expect([Math.round(box.y), Math.round(box.height)]).toEqual([0, 700])
  await expect(edgeOf(page)).toBeHidden()
})

test('a click outside closes the drawer, and one on another card shows that card in it', async ({ openFake }) => {
  const page = await open(openFake)
  const drawer = drawerOf(page)
  await page.locator('[data-card]').filter({ hasNotText: 'Design the board' }).first().click()
  await expect(drawer).toBeVisible()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Design the board' })).toHaveCount(0)
  // A press that starts inside and ends outside, as selecting its text does, leaves it open.
  const box = (await drawer.boundingBox())!
  await page.mouse.move(box.x + 60, box.y + 200)
  await page.mouse.down()
  await page.mouse.move(box.x - 60, box.y + 200)
  await page.mouse.up()
  await expect(drawer).toBeVisible()
  await page.getByText('Collide', { exact: true }).first().click()
  await expect(drawer).toBeHidden()
})

test('a window made narrower holds the width within its limit, and wider gives it back', async ({ openFake }) => {
  const page = await open(openFake)
  const drawer = drawerOf(page)
  await drag(page, -300)
  expect(await widthOf(drawer)).toBe(760)
  await page.setViewportSize({ width: 1000, height: 700 })
  await expect.poll(() => widthOf(drawer)).toBe(700)
  await page.setViewportSize({ width: 1280, height: 720 })
  await expect.poll(() => widthOf(drawer)).toBe(760)
})

test('an event for the task reads it again, and the drawer shows what the file now says', async ({ openFake }) => {
  const page = await open(openFake)
  const drawer = drawerOf(page)
  await expect(drawer).toContainText('Draw the board.')
  const gets = () => page.evaluate(() => window.collideFake.calls().filter((method) => method === 'task.get').length)
  const before = await gets()
  await page.evaluate(() =>
    window.collideFake.edit('plan:ts-0002-bb', { body: 'Draw the board again.', version: 'v2' }),
  )
  await page.evaluate(() => window.collideFake.announce('plan', 'plan:ts-0002-bb'))
  await expect(drawer).toContainText('Draw the board again.')
  expect(await gets()).toBeGreaterThan(before)
  // The drawer stayed where it was: the same task, and the width and folds as they were.
  await expect(drawer.getByRole('heading', { level: 2, name: 'Design the board' })).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
})

test('the hostile body shows as text in the drawer, and nothing leaves the page or runs', async ({ openFake }) => {
  const requests: string[] = []
  const dialogs: string[] = []
  const page = await openFake(WORLD, (made) => {
    made.on('request', (request) => requests.push(request.url()))
    made.on('dialog', (dialog) => {
      dialogs.push(dialog.message())
      void dialog.dismiss()
    })
  })
  await card(page, 'A hostile body').click()
  const drawer = drawerOf(page)
  await expect(drawer.getByRole('heading', { level: 4, name: 'Steps' })).toBeVisible()
  await expect(drawer).toContainText("<script>window.__pwned = 'script'</script>")
  await expect(drawer.locator('script, img')).toHaveCount(0)
  await expect(drawer.getByRole('button', { name: 'script link' })).toHaveCount(0)
  expect(await page.evaluate((flag) => (window as unknown as Record<string, unknown>)[flag], PWNED)).toBeUndefined()
  expect(requests.filter((url) => url.startsWith(ELSEWHERE))).toEqual([])
  expect(dialogs).toEqual([])
})

// The drawer of a task of the plan's flow (ts-0281-um; notes 89 to 96 of the board mock): the `tasks-flow` world.
// The page stands on 6 Dec 2026, so the decision answered on the 5th is of yesterday.
async function openFlowTask(
  openFake: (world: string, watch?: (page: Page) => Promise<void>) => Promise<Page>,
  title: string,
) {
  const page = await openFake('tasks-flow', onDay(2026, 12, 6))
  for (const name of [/^Done\s*8$/, /^Dropped\s*3$/]) {
    await page.getByRole('button', { name }).click()
  }
  await card(page, title).click()
  const drawer = drawerOf(page)
  await expect(drawer.getByRole('heading', { level: 2, name: title })).toBeVisible()
  return { page, drawer }
}

test('a done task with work left out shows the warning above its parts', async ({ openFake }) => {
  const { drawer } = await openFlowTask(openFake, 'Done, work left out')
  const warning = drawer.locator('[data-slot="callout"]')
  await expect(warning).toHaveCount(1)
  await expect(warning).toHaveAttribute('data-tone', 'warning')
  await expect(warning).toContainText('Done, with 3 items under Not done that no task carries.')
  await expect(warning).toContainText('The task stays done, and nothing is refused.')
  // It sits above the first part.
  const above = await warning.evaluate((each) => {
    const first = each.closest('aside')!.querySelector('[data-part]')!
    return each.getBoundingClientRect().bottom <= first.getBoundingClientRect().top
  })
  expect(above).toBe(true)
})

test('a reopened task shows where it came from, and who moved it', async ({ openFake }) => {
  const { drawer } = await openFlowTask(openFake, 'Reopened with a reason')
  const note = drawer.locator('[data-slot="callout"]')
  await expect(note).toHaveAttribute('data-tone', 'info')
  await expect(note).toContainText('Reopened from Done: The fix broke the build')
  await expect(note).toContainText('By you, Yesterday.')
})

test('an id in the reason of a fold opens that task', async ({ openFake }) => {
  const { drawer } = await openFlowTask(openFake, 'Folded into another')
  const note = drawer.locator('[data-slot="callout"]')
  await expect(note).toContainText('Dropped from Ready: folded into ts-9011-kk')
  await note.getByRole('button', { name: 'ts-9011-kk' }).click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Takes the fold' })).toBeVisible()
})

test('the wait of a task in review is a warning on a person, and says who set it', async ({ openFake }) => {
  const { drawer } = await openFlowTask(openFake, 'Waits on a person')
  const wait = drawer.locator('[data-slot="callout"]')
  await expect(wait).toHaveAttribute('data-tone', 'warning')
  await expect(wait).toContainText('Waiting on you: Pick the header colour')
  await expect(wait).toContainText('Set by you. It clears when the task leaves review.')
})

test('a reason of 200 characters wraps and the drawer does not widen', async ({ openFake }) => {
  const { drawer } = await openFlowTask(openFake, 'Superseded by another')
  await expect(drawer.locator('[data-slot="callout"]')).toContainText('and that is quite enough for now')
  const widths = await drawer.evaluate((each) => {
    const callout = each.querySelector('[data-slot="callout"]')!
    const { scrollWidth, clientWidth } = callout
    return { drawer: each.clientWidth, scroll: each.scrollWidth, callout: scrollWidth, shown: clientWidth }
  })
  expect(widths.scroll).toBeLessThanOrEqual(widths.drawer)
  expect(widths.callout).toBeLessThanOrEqual(widths.shown)
})

test('a Carries part counts the open tasks, and a click opens a carried task', async ({ openFake }) => {
  const { drawer } = await openFlowTask(openFake, 'Done, carries open work')
  await expect(partBar(drawer, 'Carries 2 of 3 open')).toBeVisible()
  await drawer.getByRole('button', { name: /Takes the fold/ }).click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Takes the fold' })).toBeVisible()
  // It is carried, and it absorbed a fold; the way back is a link.
  await expect(partBar(drawer, 'Carried by')).toBeVisible()
  await expect(partBar(drawer, 'Absorbed')).toBeVisible()
})

// The drawer's list of decisions (ts-0282-ba; note 91 of the board mock): the questions of the `tasks-flow` world.
test('the Decisions part lists the questions of a task, newest first, with the open ones counted on its bar', async ({
  openFake,
}) => {
  const { drawer } = await openFlowTask(openFake, 'Has decisions')
  await expect(partBar(drawer, 'Decisions 1 open')).toBeVisible()
  const rows = drawer.locator('[data-decision]')
  await expect(rows).toHaveCount(7)
  await expect(rows.first()).toHaveAttribute('data-decision', 'qu-0013-ff')
  await expect(rows.nth(1)).toHaveAttribute('data-decision', 'qu-0012-aa')
  await expect(drawer.locator('[data-decision="qu-0012-aa"] [data-option]')).toHaveText([
    'Everywhere (Recommended)',
    'Only there',
    'Nowhere',
  ])
  await expect(drawer.locator('[data-decision="qu-0011-bb"]')).toContainText('Chose Keep the old logo')
  await expect(drawer.locator('[data-decision="qu-0011-bb"]')).toContainText('Yesterday')
  await expect(drawer.locator('[data-decision="qu-0009-dd"]')).toContainText('Chose Use the new logo (Recommended)')
  await expect(drawer.locator('[data-decision="qu-0010-cc"]')).toContainText('In your words: Only on the sign-in page,')
  await expect(drawer.locator('[data-decision="qu-0007-gg"]')).toContainText('Dropped')
})

test('Answer on the Overview shows the Overview', async ({ openFake }) => {
  const { page, drawer } = await openFlowTask(openFake, 'Has decisions')
  await drawer.getByRole('button', { name: 'Answer on the Overview' }).click()
  await expect(page.getByRole('region', { name: 'Overview' })).toBeVisible()
})

test('the id of a question opens its task, and a ruling and the one it replaces name each other', async ({
  openFake,
}) => {
  const { drawer } = await openFlowTask(openFake, 'Has decisions')
  const ruling = drawer.locator('[data-decision="qu-0013-ff"]')
  await expect(ruling).toContainText('Replaces qu-0008-ee')
  await expect(drawer.locator('[data-decision="qu-0008-ee"]')).toContainText('Superseded by qu-0013-ff')
  await ruling.getByRole('button', { name: 'qu-0008-ee' }).click()
  // Both questions have the same title, so the task opened is told by the id in the drawer's header.
  await expect(drawer.locator('header')).toContainText('qu-0008-ee')
})

test('a task with only an open question has the part, and a task with none does not', async ({ openFake }) => {
  const { page, drawer } = await openFlowTask(openFake, 'Has only an open question')
  await expect(partBar(drawer, 'Decisions 1 open')).toBeVisible()
  await card(page, 'Plain task').click()
  await expect(drawer.getByRole('heading', { level: 2, name: 'Plain task' })).toBeVisible()
  await expect(drawer.getByRole('button', { name: /^Decisions/ })).toHaveCount(0)
})

// The path back through the drawer (ts-0284-xk; note 99 of the board mock): the `tasks-drawer` world has a chain of
// tasks that wait on each other, which the links of the drawer open one after the other.

/** The key of the drawer's back step: the command key on a Mac, Ctrl elsewhere. */
async function backKey(page: Page): Promise<string> {
  const mac = await page.evaluate(() => /Mac|iPhone|iPad/.test(navigator.platform))
  return `${mac ? 'Meta' : 'Control'}+[`
}

function heading(drawer: Locator, title: string) {
  return drawer.getByRole('heading', { level: 2, name: title })
}

/** Build the Tasks page, then Design the board, then Write the parser, each from the link row of the one before. */
async function walkTheChain(openFake: (world: string) => Promise<Page>) {
  const page = await open(openFake, 'Build the Tasks page')
  const drawer = drawerOf(page)
  await expect(drawer.locator('[data-crumbs]')).toHaveCount(0)
  await drawer.getByRole('button', { name: /Design the board/ }).click()
  await expect(heading(drawer, 'Design the board')).toBeVisible()
  await drawer.getByRole('button', { name: /Write the parser/ }).click()
  await expect(heading(drawer, 'Write the parser')).toBeVisible()
  return { page, drawer }
}

test('tasks opened from the drawer make a path of crumbs by short id, with the title on hover', async ({
  openFake,
}) => {
  const { drawer } = await walkTheChain(openFake)
  const crumbs = drawer.locator('[data-crumbs]')
  await expect(crumbs.locator('[data-crumb]')).toHaveCount(2)
  await expect(crumbs.locator('[data-crumb="0"]')).toHaveAttribute('title', 'Build the Tasks page')
  await expect(crumbs.locator('[data-crumb="0"]')).toContainText('0003-cc')
  await expect(crumbs.locator('[data-crumb="1"]')).toHaveAttribute('title', 'Design the board')
  // The task shown ends the path as plain text.
  await expect(crumbs.locator('[aria-current="page"]')).toContainText('0001-aa')
  await expect(crumbs.getByRole('button', { name: 'Back to Design the board' })).toHaveAttribute(
    'title',
    /^Back to Design the board \((⌘|Ctrl\+)\[\)$/,
  )
})

test('a crumb shows its task, drops those after it, and puts the focus on the heading', async ({ openFake }) => {
  const { drawer } = await walkTheChain(openFake)
  await drawer.locator('[data-crumb="0"]').click()
  await expect(heading(drawer, 'Build the Tasks page')).toBeVisible()
  await expect(heading(drawer, 'Build the Tasks page')).toBeFocused()
  await expect(drawer.locator('[data-crumbs]')).toHaveCount(0)
})

test('the arrow, and the key, go one back', async ({ openFake }) => {
  const { page, drawer } = await walkTheChain(openFake)
  await drawer.getByRole('button', { name: 'Back to Design the board' }).click()
  await expect(heading(drawer, 'Design the board')).toBeFocused()
  await expect(drawer.locator('[data-crumb]')).toHaveCount(1)
  await page.keyboard.press(await backKey(page))
  await expect(heading(drawer, 'Build the Tasks page')).toBeVisible()
  await expect(drawer.locator('[data-crumbs]')).toHaveCount(0)
  // With no path left, the key does nothing.
  await page.keyboard.press(await backKey(page))
  await expect(heading(drawer, 'Build the Tasks page')).toBeVisible()
})

test('Escape closes the drawer and ends the path, and a card starts a new one', async ({ openFake }) => {
  const { page, drawer } = await walkTheChain(openFake)
  await page.keyboard.press('Escape')
  await expect(drawer).toHaveCount(0)
  await card(page, 'Design the board').click()
  await expect(heading(drawerOf(page), 'Design the board')).toBeVisible()
  await expect(drawerOf(page).locator('[data-crumbs]')).toHaveCount(0)
})

test('a card clicked with a path open starts a new path', async ({ openFake }) => {
  const { page, drawer } = await walkTheChain(openFake)
  await card(page, 'Review the wire').click()
  await expect(heading(drawer, 'Review the wire')).toBeVisible()
  await expect(drawer.locator('[data-crumbs]')).toHaveCount(0)
})

test('opening a task that is already on the path goes back to it', async ({ openFake }) => {
  const { drawer } = await walkTheChain(openFake)
  // Write the parser has no link back to the first; its Unblocks row leads to the one before.
  await drawer.locator('[data-open="plan:ts-0002-bb"]').click()
  await expect(heading(drawer, 'Design the board')).toBeVisible()
  await expect(drawer.locator('[data-crumb]')).toHaveCount(1)
  await expect(drawer.locator('[data-crumb="0"]')).toHaveAttribute('title', 'Build the Tasks page')
})

test('a task that left the board is skipped going back, and the drawer says so when its crumb is clicked', async ({
  openFake,
}) => {
  const { page, drawer } = await walkTheChain(openFake)
  await page.evaluate(() => {
    window.collideFake.remove('plan:ts-0002-bb')
    window.collideFake.announce('plan', 'plan:ts-0002-bb', 'task.removed')
  })
  // The crumb is still there, and the arrow goes past it to the one before.
  await expect(drawer.getByRole('button', { name: 'Back to Build the Tasks page' })).toBeVisible()
  await drawer.locator('[data-crumb="1"]').click()
  await expect(drawer.getByRole('status')).toHaveText('This task is no longer on the board.')
  await expect(heading(drawer, '0002-bb')).toBeFocused()
  await drawer.getByRole('button', { name: 'Back to Build the Tasks page' }).click()
  await expect(heading(drawer, 'Build the Tasks page')).toBeVisible()
})

test('past three earlier tasks the middle ones fold into one crumb, which unfolds in place', async ({ openFake }) => {
  const page = await openFake('tasks-trail')
  await card(page, 'Step one').click()
  const drawer = drawerOf(page)
  for (const title of ['Step two', 'Step three', 'Step four', 'Step five']) {
    await drawer.locator(`[data-open]`, { hasText: title }).click()
    await expect(heading(drawer, title)).toBeVisible()
  }
  // Four earlier tasks: the first, the fold, and the last two.
  const crumbs = drawer.locator('[data-crumbs]')
  await expect(crumbs.locator('[data-crumb]')).toHaveCount(3)
  const fold = crumbs.getByRole('button', { name: 'Show the whole path' })
  await expect(fold).toHaveAttribute('title', 'Step two')
  await fold.click()
  await expect(crumbs.locator('[data-crumb]')).toHaveCount(4)
  await expect(fold).toHaveCount(0)
  // The next step folds it again.
  await drawer.locator('[data-open]', { hasText: 'Step six' }).click()
  await expect(crumbs.locator('[data-crumb]')).toHaveCount(3)
  await expect(crumbs.getByRole('button', { name: 'Show the whole path' })).toHaveAttribute(
    'title',
    'Step two › Step three',
  )
})
