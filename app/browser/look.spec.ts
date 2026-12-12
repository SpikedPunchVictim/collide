// `pnpm look` (ts-0224-tj), end to end: the command starts the page over the test bridge on a short root with S6's
// fixture board, an ask over fake Claude draws its chip, and the command stops it and leaves nothing. It uses the
// bridge and the page that the global setup builds. Nothing launches a real agent: the look is a fake one, and its
// `HOME` and `PATH` are the test's own. The look is stopped whether the test passed or not, and a process that names
// its folder and is still there fails the test.
import { execFile } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, realpathSync, rmSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { expect, test } from '@playwright/test'
import { Chrome } from './support/chrome.ts'
import { SOURCE_ROOT, processesNaming } from './support/world.ts'

const LOOK = join(SOURCE_ROOT, 'scripts', 'look.ts')
const PAGE = process.env.COLLIDE_BRIDGE_PAGE ?? ''
const WITHIN = 60_000

const TITLES = [
  'Accept fractions in quantities',
  'Treat unit spellings as one unit',
  'Say what was wrong with a quantity',
  'Warn earlier about expiry',
  'Quiet hours for reminders',
  'No reminders for items without an expiry date',
  'Show days left in the list',
  'Low-stock report shows the shelf',
  'Quote commas in the CSV export',
  'Round report totals',
  'Keep a backup before upgrading the data file',
  'Do not corrupt the data file on a crash',
]

interface Done {
  code: number
  stdout: string
  stderr: string
}

/** Runs `node scripts/look.ts` with an environment of its own: the `HOME` is a temp folder, never the person's. */
function look(home: string, ...args: string[]): Promise<Done> {
  const env = { PATH: `${dirname(process.execPath)}:/usr/bin:/bin`, HOME: home }
  return new Promise((resolve) => {
    execFile(process.execPath, [LOOK, ...args], { env, timeout: 240_000 }, (failure, stdout, stderr) => {
      const code = failure === null ? 0 : typeof failure.code === 'number' ? failure.code : 1
      resolve({ code, stdout, stderr })
    })
  })
}

const field = (out: string, name: string): string => {
  const found = new RegExp(`^${name}: (.*)$`, 'm').exec(out)
  if (found === null) throw new Error(`the look printed no \`${name}:\` line:\n${out}`)
  return found[1]!
}

/** A folder of the test's own, directly below `/tmp`: macOS's own temp folder is too long for a socket path. */
function scratchFolder(): { dir: string; base: string; home: string } {
  const dir = realpathSync(mkdtempSync('/tmp/lk-'))
  const base = join(dir, 'base')
  const home = join(dir, 'home')
  mkdirSync(base)
  mkdirSync(home)
  return { dir, base, home }
}

const looksIn = (base: string): string[] =>
  readdirSync(base)
    .filter((name) => name.startsWith('look.'))
    .map((name) => join(base, name))

test.describe('pnpm look', () => {
  test.setTimeout(360_000)

  test('shows the fixture board, an ask draws its chip, and stop leaves nothing', async () => {
    const { dir, base, home } = scratchFolder()
    let chrome: Chrome | null = null
    let left: string[] = []
    try {
      const started = await look(home, 'start', '--agent', 'fake', '--base', base, '--page', PAGE)
      expect(started.stderr).toBe('')
      expect(started.code, started.stdout).toBe(0)
      const root = field(started.stdout, 'root')
      expect(root.startsWith(`${base}/look.`)).toBe(true)
      const url = field(started.stdout, 'page')
      const bridge = new URL(url)
      const token = new URLSearchParams(bridge.hash.slice(1)).get('token')!

      // The page is served, and the bridge answers a call that carries the token and none that does not.
      const served = await fetch(`${bridge.origin}/`)
      expect(served.status).toBe(200)
      const listed = await fetch(`${bridge.origin}/rpc`, {
        method: 'POST',
        headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
        body: JSON.stringify({ method: 'board.list', params: {} }),
      })
      const boards = ((await listed.json()) as { result: { boards: { root: string }[] } }).result.boards
      expect(boards.map((board) => board.root)).toEqual([join(root, 'larder')])
      const refused = await fetch(`${bridge.origin}/rpc`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ method: 'board.list', params: {} }),
      })
      expect(refused.status).not.toBe(200)

      const status = await look(home, 'status', root)
      expect(status.code, status.stderr).toBe(0)
      expect(status.stdout).toContain('running')

      chrome = await Chrome.launch()
      const page = await chrome.context.newPage()
      await page.goto(url)
      for (const title of TITLES) {
        await expect(page.getByRole('button', { name: title }), title).toBeVisible({ timeout: WITHIN })
      }

      // An ask over fake Claude: it draws the lens and the chip that says what changed.
      await page.getByRole('button', { name: 'Ask an agent', exact: true }).click()
      const box = page.getByRole('dialog', { name: 'Ask an agent' })
      await box.getByLabel('Ask', { exact: true }).fill('show me tasks that can be grouped')
      await box.getByRole('button', { name: 'Ask the agent', exact: true }).click()
      const chip = page.getByRole('region', { name: 'What the ask changed' })
      await expect(chip).toBeVisible({ timeout: WITHIN })
      await expect(chip).toContainText('Related code')
      await expect(chip).toContainText("The agent's words, unverified")
      const lens = page.getByRole('region', { name: 'Lens', exact: true })
      await expect(lens.getByRole('region', { name: 'Quantities', exact: true })).toContainText(TITLES[0]!)

      const stopped = await look(home, 'stop', root)
      expect(stopped.code, stopped.stderr).toBe(0)
      expect(existsSync(root)).toBe(false)
      left = processesNaming(dir).map((p) => `${p.pid} ${p.command}`)
    } finally {
      // Whatever the test did, no look is left: stop each one the base holds, then check.
      for (const root of looksIn(base)) await look(home, 'stop', root)
      if (chrome !== null) expect(await (chrome as Chrome).close(), 'nothing of Chrome is left running').toEqual([])
      expect(looksIn(base), 'no look folder is left').toEqual([])
      rmSync(base, { recursive: true })
      rmSync(home, { recursive: true })
      rmSync(dir, { recursive: true })
    }
    expect(left, 'no process names the look').toEqual([])
  })

  test('refuses a base that is too long for a shim socket, before it makes anything', async () => {
    const { dir, base, home } = scratchFolder()
    try {
      const long = join(base, 'x'.repeat(70))
      mkdirSync(long)
      const refused = await look(home, 'start', '--agent', 'fake', '--base', long, '--page', PAGE)
      expect(refused.code).not.toBe(0)
      expect(refused.stderr).toMatch(/\/ask\/shim\/s is \d+ bytes, over the 103-byte limit/)
      expect(refused.stderr).toContain(long)
      expect(readdirSync(long), 'nothing was made in the base').toEqual([])
      expect(processesNaming(dir)).toEqual([])
    } finally {
      rmSync(dir, { recursive: true })
    }
  })

  test('stop refuses a folder that is not the root of a look, and removes nothing', async () => {
    const { dir, base, home } = scratchFolder()
    try {
      const other = join(base, 'look.NotOurs')
      mkdirSync(other)
      const refused = await look(home, 'stop', other)
      expect(refused.code).not.toBe(0)
      expect(refused.stderr).toContain('marker')
      expect(existsSync(other)).toBe(true)
    } finally {
      rmSync(dir, { recursive: true })
    }
  })
})
