// The task flow of the plan pack through a real daemon (ts-0287-xf; Stage 6d, Tests). The fake-owner specs of the
// stage (`fake-flow`, `fake-drawer`) each check one part against a scripted page. This one writes the plan pack's own
// files for a made-up board, lets the daemon and the built-in pack read them, and checks in the real window that what
// the pack writes (fields and links) is what the chips, the decisions list and the drawer's path show. Then it changes
// the board through the daemon's own `task.apply`, as the page's ops do, and the page follows with no reload.
//
// No agent runs, and nothing here reaches the network, the real `claude` or the keychain: the world is
// `support/world.ts`.
// A failure names the item whose part failed (`ts-0280-sf` and so on), which is the part's own name below.
import { type Locator, type Page } from '@playwright/test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { expect, test } from './support/fixtures.ts'
import { WITHIN, start, trust, until } from './support/octo-board.ts'
import { type World, git } from './support/world.ts'

const EPIC_DIR = '.collide/planning/epics/ep-7001-aa-flow'

/** A task of the board. `extra` is more frontmatter, `body` is what follows it. Ids and words are made up. */
interface Item {
  readonly dir: 'tasks' | 'questions'
  readonly id: string
  readonly kind: 'task' | 'question'
  readonly status: string
  readonly title: string
  readonly links?: readonly string[]
  readonly extra?: readonly string[]
  readonly body?: string
}

const PICK = 'Pick the header colour, then merge it'

const ITEMS: readonly Item[] = [
  // ts-0280-sf: the wait of a task in review, and one left on a task that is active.
  {
    dir: 'tasks',
    id: 'ts-7101-aa',
    kind: 'task',
    status: 'review',
    title: 'Review waits on a person',
    extra: ['waiting: "person"', `clears: "${PICK}"`, 'waiting_by: "person"'],
  },
  {
    dir: 'tasks',
    id: 'ts-7102-bb',
    kind: 'task',
    status: 'active',
    title: 'Active keeps an old wait',
    extra: ['waiting: "person"', 'clears: "Say yes"', 'waiting_by: "person"'],
  },
  // A done task that carries an open one, a done task that leaves work out, and one that leaves it out by design.
  {
    dir: 'tasks',
    id: 'ts-7103-cc',
    kind: 'task',
    status: 'done',
    title: 'Finished, carries open work',
    links: ['{ type: carries, to: ts-7104-dd }'],
  },
  { dir: 'tasks', id: 'ts-7104-dd', kind: 'task', status: 'ready', title: 'Carried work waiting' },
  {
    dir: 'tasks',
    id: 'ts-7105-ee',
    kind: 'task',
    status: 'done',
    title: 'Finished, with work left over',
    body: '## Goal\n\n### Not done\n\n- Handle the empty case\n',
  },
  {
    dir: 'tasks',
    id: 'ts-7106-ff',
    kind: 'task',
    status: 'done',
    title: 'Finished, left over by design',
    body: '## Goal\n\n### Not done, by design\n\n- Windows\n',
  },
  // ts-0282-ba: a task with three questions linked. The newest is open and replaces the oldest; the middle one is
  // answered.
  { dir: 'tasks', id: 'ts-7107-gg', kind: 'task', status: 'ready', title: 'Task with decisions' },
  {
    dir: 'questions',
    id: 'qu-7201-aa',
    kind: 'question',
    status: 'dropped',
    title: 'Which logo goes on the header',
    links: ['{ type: raised-by, to: ts-7107-gg }'],
    body: '## Question\n\n## Decision\n',
  },
  {
    dir: 'questions',
    id: 'qu-7202-bb',
    kind: 'question',
    status: 'resolved',
    title: 'Where does the log go',
    links: ['{ type: informs, to: ts-7107-gg }'],
    extra: [
      'options: ["Keep the old logo", "Use the new logo"]',
      'recommended: "Use the new logo"',
      'resolved_by: "human:2026-12-05"',
    ],
    body: '## Question\n\n## Decision\n\nKeep the old logo\n',
  },
  {
    dir: 'questions',
    id: 'qu-7203-cc',
    kind: 'question',
    status: 'open',
    title: 'Which pages show the logo',
    links: ['{ type: raised-by, to: ts-7107-gg }', '{ type: supersedes, to: qu-7201-aa }'],
    extra: ['options: ["Nowhere", "Everywhere", "Only there"]', 'recommended: "Everywhere"'],
    body: '## Question\n\n## Decision\n',
  },
  // ts-0284-xk: three tasks in a chain, each waiting on the next, so that each opens from a link row of the one before.
  {
    dir: 'tasks',
    id: 'ts-7108-hh',
    kind: 'task',
    status: 'ready',
    title: 'Chain step one',
    links: ['{ type: blocked-by, to: ts-7109-ii }'],
  },
  {
    dir: 'tasks',
    id: 'ts-7109-ii',
    kind: 'task',
    status: 'ready',
    title: 'Chain step two',
    links: ['{ type: blocked-by, to: ts-7110-jj }'],
  },
  { dir: 'tasks', id: 'ts-7110-jj', kind: 'task', status: 'ready', title: 'Chain step three' },
]

function fileOf(item: Item): string {
  const extra = item.extra ?? []
  const links = item.links === undefined ? ['links: []'] : ['links:', ...item.links.map((link) => `  - ${link}`)]
  const lines = [
    '---',
    `id: ${item.id}`,
    `kind: ${item.kind}`,
    `status: ${item.status}`,
    `title: "${item.title}"`,
    'owners: []',
    ...extra,
    ...links,
    '---',
    '',
  ]
  return `${lines.join('\n')}\n${item.body ?? '## Goal\n'}`
}

function write(world: World, path: string, text: string) {
  const file = join(world.repo, path)
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, text)
}

/** Writes the plan's files for the made-up board and commits them. */
function fill(world: World) {
  const epic = '---\nid: ep-7001-aa\nkind: epic\nstatus: active\ntitle: "Flow epic"\nowners: []\nlinks: []\n---\n'
  write(world, `${EPIC_DIR}/epic.md`, epic)
  for (const item of ITEMS) {
    write(world, `${EPIC_DIR}/${item.dir}/${item.id}-work.md`, fileOf(item))
  }
  git(world.repo, 'add', '.')
  git(world.repo, 'commit', '-q', '-m', 'the flow fixture')
}

/** Opens the repository as a board, trusts it, and waits until the plan source lists the epic and every item. */
async function openFlowBoard(world: World): Promise<string> {
  const opened = await world.rpc<{ board: { id: string } }>('board.open', { root: world.repo, init_git: false })
  const board = opened.board.id
  await trust(world, board)
  let seen = ''
  await until(
    'the plan source lists the flow board',
    async () => {
      const listed = await world.rpc<{ refreshing: boolean; tasks: { key: string }[]; invalid?: unknown[] }>(
        'task.list',
        { board },
      )
      seen = JSON.stringify({ tasks: listed.tasks.length, invalid: listed.invalid })
      return !listed.refreshing && listed.tasks.length === ITEMS.length + 1 ? listed : undefined
    },
    () => seen,
  )
  return board
}

/** Runs one part of the check. A failure says which item's part it was, and what it looked at. */
async function part<T>(item: string, what: string, run: () => Promise<T>): Promise<T> {
  return test.step(`${item}: ${what}`, async () => {
    try {
      return await run()
    } catch (failure) {
      const text = failure instanceof Error ? failure.message : String(failure)
      throw new Error(`${item}, ${what}\n${text}`, { cause: failure })
    }
  })
}

const card = (page: Page, title: string) => page.locator('[data-card]', { hasText: title })
const chip = (page: Page, title: string, words: string | RegExp) =>
  card(page, title).locator('[data-slot="badge"]', { hasText: words })
const drawerOf = (page: Page) => page.getByRole('complementary', { name: 'Task drawer' })
const heading = (drawer: Locator, title: string) => drawer.getByRole('heading', { level: 2, name: title })
const column = (page: Page, name: string) => page.getByRole('region', { name, exact: true })

/** Opens the page and the Done and Dropped columns, which are folded until a person opens them. */
async function openFlowPage(world: World, openPage: (world: World) => Promise<Page>): Promise<Page> {
  const page = await openPage(world)
  await expect(card(page, 'Review waits on a person')).toBeVisible({ timeout: WITHIN })
  for (const name of [/^Done\s*\d+$/, /^Dropped\s*\d+$/]) await page.getByRole('button', { name }).click()
  await expect(card(page, 'Finished, carries open work')).toBeVisible()
  return page
}

/** The key of the drawer's back step: the command key on a Mac, Ctrl elsewhere. */
async function backKey(page: Page): Promise<string> {
  const mac = await page.evaluate(() => /Mac|iPhone|iPad/.test(navigator.platform))
  return `${mac ? 'Meta' : 'Control'}+[`
}

test('the chips, the decisions list and the drawer path show what the plan pack wrote', async ({
  startWorld,
  openPage,
}) => {
  const world = await start(startWorld)
  fill(world)
  await openFlowBoard(world)
  const page = await openFlowPage(world, openPage)

  await part('ts-0280-sf', 'the wait chip is on the review card and not on an active one', async () => {
    const waiting = chip(page, 'Review waits on a person', 'Waiting on you:')
    await expect(waiting).toHaveAttribute('data-tone', 'warning')
    await expect(waiting).toHaveAttribute('title', `Waiting on you: ${PICK}`)
    await expect(card(page, 'Active keeps an old wait')).toBeVisible()
    await expect(chip(page, 'Active keeps an old wait', /Waiting/)).toHaveCount(0)
    await expect(column(page, 'Active').getByText('Waiting on you')).toHaveCount(0)
  })

  await part('ts-0280-sf', 'the carries chip, and the warning where work is left', async () => {
    await expect(chip(page, 'Finished, carries open work', 'Carries 1 open')).toHaveAttribute('data-tone', 'info')
    await expect(chip(page, 'Finished, with work left over', '1 not done, not carried')).toHaveAttribute(
      'data-tone',
      'warning',
    )
    await expect(card(page, 'Finished, left over by design')).toBeVisible()
    await expect(chip(page, 'Finished, left over by design', /not done|Carries/)).toHaveCount(0)
    await expect(chip(page, 'Finished, with work left over', /Carries/)).toHaveCount(0)
  })

  await part('ts-0282-ba', 'the decisions list, newest first, with the old one struck', async () => {
    await card(page, 'Task with decisions').click()
    const drawer = drawerOf(page)
    await expect(heading(drawer, 'Task with decisions')).toBeVisible()
    await expect(drawer.getByRole('button', { name: 'Decisions 1 open', exact: true })).toBeVisible()
    await expect(drawer.locator('[data-decision]')).toHaveCount(3)
    const rows = drawer.locator('[data-decision]')
    const ids = await rows.evaluateAll((all) => all.map((row) => row.getAttribute('data-decision')))
    expect(ids, 'newest first').toEqual(['qu-7203-cc', 'qu-7202-bb', 'qu-7201-aa'])

    const open = drawer.locator('[data-decision="qu-7203-cc"]')
    await expect(open.locator('[data-option]')).toHaveText(['Everywhere (Recommended)', 'Nowhere', 'Only there'])
    await expect(open).toContainText('Replaces qu-7201-aa')
    const answered = drawer.locator('[data-decision="qu-7202-bb"]')
    await expect(answered).toContainText('Chose Keep the old logo')
    const old = drawer.locator('[data-decision="qu-7201-aa"]')
    await expect(old).toContainText('Superseded by qu-7203-cc')
    await expect(old.getByText('Which logo goes on the header', { exact: true })).toHaveCSS(
      'text-decoration-line',
      'line-through',
    )
    await expect(open.getByText('Which pages show the logo', { exact: true })).not.toHaveCSS(
      'text-decoration-line',
      'line-through',
    )
    await page.keyboard.press('Escape')
    await expect(drawer).toHaveCount(0)
  })

  await part('ts-0284-xk', 'the path: crumb, key, new card, close', async () => {
    const drawer = drawerOf(page)
    const crumbs = drawer.locator('[data-crumb]')
    const walk = async () => {
      await drawer.getByRole('button', { name: /Chain step two/ }).click()
      await expect(heading(drawer, 'Chain step two')).toBeVisible()
      await drawer.getByRole('button', { name: /Chain step three/ }).click()
      await expect(heading(drawer, 'Chain step three')).toBeVisible()
    }
    await card(page, 'Chain step one').click()
    await expect(heading(drawer, 'Chain step one')).toBeVisible()
    await expect(crumbs).toHaveCount(0)
    await walk()
    await expect(crumbs).toHaveCount(2)
    await expect(drawer.locator('[data-crumb="0"]')).toHaveAttribute('title', 'Chain step one')
    await expect(drawer.locator('[data-crumb="1"]')).toHaveAttribute('title', 'Chain step two')

    // Back through a crumb: the task of the crumb, and the path ends there.
    await drawer.locator('[data-crumb="0"]').click()
    await expect(heading(drawer, 'Chain step one')).toBeVisible()
    await expect(crumbs).toHaveCount(0)

    // Back through the key: one step at a time.
    await walk()
    await page.keyboard.press(await backKey(page))
    await expect(heading(drawer, 'Chain step two')).toBeVisible()
    await expect(crumbs).toHaveCount(1)

    // A card starts a new path.
    await card(page, 'Carried work waiting').click()
    await expect(heading(drawer, 'Carried work waiting')).toBeVisible()
    await expect(crumbs).toHaveCount(0)

    // Closing ends the path.
    await card(page, 'Chain step one').click()
    await drawer.getByRole('button', { name: /Chain step two/ }).click()
    await expect(crumbs).toHaveCount(1)
    await page.keyboard.press('Escape')
    await expect(drawer).toHaveCount(0)
    await card(page, 'Chain step two').click()
    await expect(heading(drawerOf(page), 'Chain step two')).toBeVisible()
    await expect(crumbs).toHaveCount(0)
  })
  expect(await page.getByRole('alert').count(), 'no error is shown').toBe(0)
})

/** One `setStatus` of the plan through the daemon, against the version the item has now. */
async function setStatus(world: World, board: string, id: string, status: string, reason?: string) {
  const got = await world.rpc<{ task: { version: string } }>('task.get', { board, id: `plan:${id}` })
  const args = reason === undefined ? { status } : { status, reason }
  const applied = await world.rpc<{ result?: { outcome: string }; problems?: unknown[] }>('task.apply', {
    board,
    source: 'plan',
    apply: { op: 'setStatus', id, version: got.task.version, args },
  })
  expect(applied.result?.outcome, `setStatus ${id} to ${status}: ${JSON.stringify(applied)}`).toBe('ok')
}

test('three changes through the daemon show on the page with no reload', async ({ startWorld, openPage }) => {
  const world = await start(startWorld)
  fill(world)
  const board = await openFlowBoard(world)
  const page = await openFlowPage(world, openPage)
  await page.evaluate(() => {
    ;(window as unknown as { kept?: boolean }).kept = true
  })
  await expect(chip(page, 'Review waits on a person', 'Waiting on you:')).toBeVisible()
  await expect(chip(page, 'Finished, carries open work', 'Carries 1 open')).toBeVisible()

  await part('ts-0275-yq', 'the wait is cleared by a move out of review', async () => {
    await setStatus(world, board, 'ts-7101-aa', 'active')
    await expect(column(page, 'Active').locator('[data-card]', { hasText: 'Review waits on a person' })).toBeVisible({
      timeout: WITHIN,
    })
    await expect(chip(page, 'Review waits on a person', /Waiting/)).toHaveCount(0)
  })

  await part('ts-0270-ds', 'a move out of done with a reason shows Reopened', async () => {
    await setStatus(world, board, 'ts-7106-ff', 'ready', 'The cut was wrong')
    const reopened = chip(page, 'Finished, left over by design', 'Reopened')
    await expect(reopened).toBeVisible({ timeout: WITHIN })
    await expect(reopened).toHaveAttribute('title', 'Reopened: The cut was wrong')
    const ready = column(page, 'Ready').locator('[data-card]', { hasText: 'Finished, left over by design' })
    await expect(ready).toBeVisible()
  })

  await part('ts-0273-ng', 'the carried task done takes the Carries chip off the task that carries it', async () => {
    await setStatus(world, board, 'ts-7104-dd', 'done')
    await expect(chip(page, 'Finished, carries open work', /Carries/)).toHaveCount(0, { timeout: WITHIN })
    await expect(column(page, 'Done').locator('[data-card]', { hasText: 'Carried work waiting' })).toBeVisible()
  })

  const kept = await page.evaluate(() => (window as unknown as { kept?: boolean }).kept)
  expect(kept, 'the page was not reloaded').toBe(true)
  expect(await page.getByRole('alert').count(), 'no error is shown').toBe(0)
})
