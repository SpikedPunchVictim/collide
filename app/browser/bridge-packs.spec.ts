// The built-in packs the bridge's daemon reads (ts-0288-te): the global setup stages them from the tree into a folder
// of the suite's own and every bridge hands its daemon that folder, so a run never reads a stale copy of the folder
// that `pnpm build:packs` leaves in the checkout. The first test is that the daemon of an ordinary world shows what
// the tree says; the second is that the folder a world names is the one its daemon reads, by a word that is in no
// other copy. Nothing launches an agent.
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { expect, test } from './support/fixtures.ts'
import { removeTree } from './support/bridge-host.ts'
import { WITHIN, fill, openBoard, until } from './support/octo-board.ts'
import { SOURCE_ROOT, type World } from './support/world.ts'
import { firstPhase } from './support/recordings.ts'

const VIEW = 'waiting-on-me'
const PACK_FILE = 'plan/pack.yaml'

/** The description the daemon gives the plan pack's view `VIEW` on a board of this world. */
async function describedBy(world: World): Promise<string | undefined> {
  fill(world)
  const board = await openBoard(world)
  let seen = ''
  const answer = await until(
    'the daemon lists the plan pack views',
    async () => {
      const listed = await world.rpc<{ views: { view: { name: string; description?: string } }[] }>('task.views', {
        board,
      })
      seen = listed.views.map((each) => each.view.name).join(', ')
      return listed.views.find((each) => each.view.name === `collide/plan/${VIEW}`)
    },
    () => seen,
  )
  return answer.view.description
}

/** The description line of `VIEW` in the text of a plan pack's `pack.yaml`. */
function descriptionIn(yaml: string): string {
  const at = yaml.indexOf(`  ${VIEW}:\n`)
  const line = yaml
    .slice(at)
    .split('\n')
    .find((each) => each.trim().startsWith('description:'))
  if (at < 0 || line === undefined) throw new Error(`no description of ${VIEW} in the pack`)
  return line.trim().slice('description:'.length).trim()
}

const plan = (packs?: string) => ({ first: firstPhase([]), path: [dirname(process.execPath)], packs })

test('the setup staged the packs from the tree, and a world reads them', async ({ startWorld }) => {
  const staged = process.env.COLLIDE_SUITE_PACKS ?? ''
  expect(staged, 'global setup staged a folder of packs for the suite').not.toBe('')
  expect(existsSync(join(staged, PACK_FILE))).toBe(true)
  const tree = readFileSync(join(SOURCE_ROOT, 'packs', PACK_FILE), 'utf8')
  expect(readFileSync(join(staged, PACK_FILE), 'utf8'), 'the staged pack is the tree\'s').toBe(tree)
  expect(staged, 'it is not the shared folder').not.toContain('builtin-packs')

  const world = await startWorld(plan())
  expect(await describedBy(world)).toBe(descriptionIn(tree))
})

test('the folder a world names is the folder its daemon reads', async ({ startWorld }) => {
  const staged = process.env.COLLIDE_SUITE_PACKS ?? ''
  const home = mkdtempSync(join(tmpdir(), 'collide-marked-packs-'))
  try {
    const marked = join(home, 'packs')
    for (const [command, args] of [
      ['/bin/cp', ['-R', staged, marked]],
      ['/bin/chmod', ['-R', 'u+w', marked]],
    ] as const) {
      const done = spawnSync(command, args)
      expect(done.status, `${command} ${args.join(' ')}`).toBe(0)
    }
    const file = join(marked, PACK_FILE)
    const text = readFileSync(file, 'utf8')
    const own = descriptionIn(text)
    writeFileSync(file, text.replace(own, 'A description that only this copy has'))

    const world = await startWorld(plan(marked))
    expect(await describedBy(world)).toBe('A description that only this copy has')
  } finally {
    removeTree(home)
  }
})
