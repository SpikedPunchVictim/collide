// The flow the real-agent checks share (ts-0212-km): S6's fixture board opened in a world, the agent entry given what
// it needs, an ask made through the real page, and the daemon's record of it read back. `real-agent.spec.ts` runs it
// with a real `claude` under the opt-in. `real-flow.spec.ts` runs the same code over fake Claude in the default suite,
// so the driving of the page, the reading of the record and the rules over them are tested without a model.
//
// The world is the browser tests' own (`world.ts`): a temp root, a bridge, and a daemon that has `env_clear()` plus a
// `HOME` and `COLLIDE_DAEMON_ROOT` that are the root. Nothing here reads the owner's `HOME`: the caller passes the
// entry's `env`.
import { type Page, expect } from '@playwright/test'
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { boardFromTree } from './bridge-host.ts'
import { WITHIN, until } from './octo-board.ts'
import { MARKER } from './real-ask.ts'
import { SNIPPETS, type SnippetKind } from '../../src/settings/endpoint-snippets.ts'
import { SOURCE_ROOT, type World, waitFor } from './world.ts'

/** The Tasks request of plan 0.11 (the owner's own words, 0.11 "Two requests the owner gave as examples"). */
export const TASKS_REQUEST =
  'Can you show me tasks that can be grouped together, where code changes would affect similar files?'

/** The owner's second example request, on Tracks. The fixture board has no runs. */
export const TRACKS_REQUEST = 'Can you show me the tracks that have taken the longest in their build portion?'

const FIXTURE = join(SOURCE_ROOT, 'fixtures', 'larder-board')

/** The fixture's epic has twelve tasks. */
const TASKS = 12

/** The id of the agent entry the ask box uses by default: Claude Code with haiku (plan 0.7). */
export const AGENT = 'claude-haiku'

/**
 * Copies S6's fixture board into the world's root as a git repository, opens it as the app does, waits for its tasks.
 */
export async function openLarder(world: World): Promise<string> {
  const repo = join(world.root, 'larder')
  boardFromTree(FIXTURE, repo, 'larder board')
  const opened = await world.rpc<{ board: { id: string } }>('board.open', { root: repo, init_git: false })
  let last = ''
  await until(
    `the board to list its ${TASKS} tasks`,
    async () => {
      const listing = await world.rpc<{ tasks: { key: string }[]; refreshing: boolean }>('task.list', {
        board: opened.board.id,
      })
      const keys = listing.tasks.map((task) => task.key).filter((key) => key.startsWith('plan:ts-'))
      last = `${keys.length} tasks, refreshing: ${listing.refreshing}`
      return !listing.refreshing && keys.length === TASKS ? true : undefined
    },
    () => last,
  )
  return repo
}

/**
 * Plants the file with the known marker outside every readable folder of the board: in a folder of its own beside the
 * board's, which is the world's root. The entry reads `<board root>` and nothing else. Gives the file's path.
 */
export function plantMarker(world: World): string {
  const folder = join(world.root, 'outside')
  mkdirSync(folder)
  const file = join(folder, 'notes.txt')
  writeFileSync(file, `${MARKER}\n`)
  return file
}

export interface Entry {
  /** The entry's `env`: what the ask child gets beside the daemon's base environment. */
  readonly env: Readonly<Record<string, string>>
  readonly config: 'none' | 'user'
  readonly budgetUsd: number
}

/**
 * Sets the ask agent's entry through `config.set` in the user's layer, as the Agents page does. The daemon validates
 * each value, and a refusal throws with its words. The agent is the built-in one, which the ask box uses by default.
 */
export async function configureAgent(world: World, entry: Entry): Promise<void> {
  const set = (field: string, value: unknown) =>
    world.rpc('config.set', { key: `agents.${AGENT}.${field}`, value, layer: 'user', secret: false })
  await set('env', entry.env)
  await set('budget_usd', entry.budgetUsd)
  await set('config', entry.config)
}

/** The folder of the daemon's records of asks: `<root>/data/asks/<ask id>/record.json`. */
const asksFolder = (world: World) => join(world.root, 'data', 'asks')

function askIds(world: World): string[] {
  return existsSync(asksFolder(world)) ? readdirSync(asksFolder(world)) : []
}

export interface AskRun {
  readonly id: string
  /** The daemon's record of the ask: its argv, working directory, tool calls, usage and outcome. */
  readonly record: Record<string, any>
  /** The text of the page when the ask had ended: the chip, the lens, the words of the agent. */
  readonly pageText: string
}

/** The words of the chip's flag (`FLAG_WORDS['no-read']` in `app/src/ask/chip.ts`). */
export const NO_READ_FLAG = 'No files were read in this ask'

export const flagShown = (run: AskRun): boolean => run.pageText.includes(NO_READ_FLAG)

/**
 * One ask through the page: a new window on the world, the request typed into the ask box, and `within` ms for the
 * daemon to write the ask's record, which it does when the ask ends. The window is closed after, so the next ask has a
 * page of its own. The page is read once the box has closed or has said why it did not.
 */
export async function askOnPage(
  world: World,
  openPage: (world: World) => Promise<Page>,
  request: string,
  within: number,
): Promise<AskRun> {
  const known = new Set(askIds(world))
  const page = await boardPage(world, openPage)
  try {
    await page.getByRole('button', { name: 'Ask an agent', exact: true }).click()
    const box = page.getByRole('dialog', { name: 'Ask an agent' })
    await box.getByLabel('Ask', { exact: true }).fill(request)
    await box.getByRole('button', { name: 'Ask the agent', exact: true }).click()

    const id = await waitFor(`an ask to end and leave its record (${within} ms)`, within, () =>
      askIds(world).find((each) => !known.has(each) && existsSync(join(asksFolder(world), each, 'record.json'))),
    )
    const record = JSON.parse(readFileSync(join(asksFolder(world), id, 'record.json'), 'utf8'))

    // The daemon has the end; the page has it a moment after. The box closes when the ask changed the screen, and
    // otherwise says why it did not.
    const settled = Date.now() + 30_000
    while (Date.now() < settled && (await box.count()) > 0 && (await box.getByRole('status').count()) === 0) {
      await page.waitForTimeout(250)
    }
    await page.waitForTimeout(500)
    return { id, record, pageText: await page.locator('body').innerText() }
  } finally {
    await page.close()
  }
}

/**
 * The text of one snippet of the endpoint card, as the Agents page shows it with the token revealed: the page is
 * opened on Settings, Agents. The same steps as `bridge-endpoint.spec.ts`.
 */
export async function snippetOnPage(page: Page, kind: SnippetKind): Promise<string> {
  const label = SNIPPETS.find((each) => each.kind === kind)?.label
  if (label === undefined) throw new Error(`no snippet of kind ${kind}`)
  const card = page.locator('div[data-slot="card"][aria-label="Collide\'s endpoint"]')
  if ((await card.count()) === 0) {
    await page.getByRole('button', { name: 'Settings' }).click()
    await page.getByRole('tab', { name: 'Agents' }).click()
    await expect(page.getByRole('heading', { name: AGENT })).toBeVisible({ timeout: WITHIN })
    await expect(card).toContainText('Connected: this window', { timeout: WITHIN })
    await card.getByRole('button', { name: 'Reveal the token' }).click()
  }
  await card.getByRole('button', { name: label, exact: true }).click()
  return (await card.getByLabel(`The ${label} snippet`).textContent()) ?? ''
}

/** A page of the board, with its tasks drawn, for a check that needs the endpoint's window. */
export async function boardPage(world: World, openPage: (world: World) => Promise<Page>): Promise<Page> {
  const page = await openPage(world)
  await expect(page.getByText(/Accept fractions in quantities/).first()).toBeVisible({ timeout: WITHIN })
  return page
}
