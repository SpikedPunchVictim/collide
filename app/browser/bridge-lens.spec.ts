// A lens saved as a snapshot through a real daemon, and the daemon started again (ts-0204-ea): an external client (the
// test posts to the shell's UI-tools endpoint, as an MCP client does) shows groups, the person saves the lens as a
// snapshot, the bridge and its daemon are ended and started again over the same folder, and the page opens the snapshot
// and draws the same groups. The snapshot is one file under the board's folder of the person's own data, and the lens
// is never saved as a view. Nothing launches an agent.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from './support/fixtures.ts'
import { WITHIN, fill, openBoard, start } from './support/octo-board.ts'

const GROUPS = [
  { name: 'Parser and board', ids: ['plan:ts-0001-aa', 'plan:ts-0002-bb'], reason: 'both change what is read' },
  { name: 'Shell', ids: ['plan:ts-0005-ee'], reason: 'it draws the shell' },
]

test('a lens saved as a snapshot is one file, survives a restart, and opens with the same groups', async ({
  startWorld,
  openPage,
}) => {
  const world = await start(startWorld)
  fill(world)
  const board = await openBoard(world)
  let page = await openPage(world)
  await expect(page.getByRole('button', { name: /Write the parser/ })).toBeVisible({ timeout: WITHIN })

  const shown = await world.mcp<{ isError?: boolean }>('tools/call', {
    name: 'show_groups',
    arguments: { surface: 'field', title: 'Related code', groups: GROUPS, rest: 'dim' },
  })
  expect(shown.isError).toBeFalsy()
  const lens = page.getByRole('region', { name: 'Lens', exact: true })
  await expect(lens.getByRole('region', { name: 'Parser and board', exact: true })).toContainText('Write the parser')
  await expect(lens.getByRole('region', { name: 'Not grouped', exact: true })).toHaveAttribute('data-rest', 'dim')

  const chip = page.getByRole('region', { name: 'What the ask changed' })
  await chip.getByRole('button', { name: 'Save snapshot…' }).click()
  const form = page.getByRole('dialog', { name: 'Save this lens as a snapshot' })
  await form.getByLabel('Name').fill('Related code, Nov 28')
  await form.getByRole('button', { name: 'Save snapshot' }).click()
  await expect(chip).toContainText('Saved as a snapshot: Related code, Nov 28')

  // One file, in the snapshots folder of the board, and not a view.
  const folder = join(world.root, '.config', 'collide', 'boards', board, 'snapshots')
  expect(readdirSync(folder)).toEqual(['Related code, Nov 28.json'])
  const file = join(folder, 'Related code, Nov 28.json')
  expect(statSync(file).mode & 0o777).toBe(0o600)
  const kept = JSON.parse(readFileSync(file, 'utf8'))
  expect(kept.lens.groups.map((group: { name: string }) => group.name)).toEqual(['Parser and board', 'Shell'])
  expect(kept.lens.groups[0].reason).toBe('both change what is read')
  expect(existsSync(join(world.root, '.config', 'collide', 'boards', board, 'views'))).toBe(false)
  const views = await world.rpc<{ views: Array<{ view: { name: string } }> }>('task.views', { board })
  expect(views.views.map((entry) => entry.view.name)).not.toContain('Related code, Nov 28')

  // The daemon ends and starts again over the same folder; the page of the first bridge is gone with it.
  await page.close()
  await world.restart()
  const listed = await world.rpc<{ snapshots: Array<{ name: string; groups: number; tasks: number }> }>(
    'task.snapshots',
    { board },
  )
  expect(listed.snapshots).toMatchObject([{ name: 'Related code, Nov 28', groups: 2, tasks: 3 }])

  page = await openPage(world)
  await expect(page.getByRole('button', { name: /Write the parser/ })).toBeVisible({ timeout: WITHIN })
  await expect(page.getByRole('region', { name: 'Lens', exact: true })).toHaveCount(0)
  await page.getByTitle('The view of this board').click()
  const menu = page.getByRole('dialog', { name: 'Views' })
  await expect(menu).toContainText('Snapshots, yours')
  await expect(menu).toContainText('a lens · saved')
  await menu.getByRole('button', { name: /^Related code, Nov 28/ }).click()
  const again = page.getByRole('region', { name: 'Lens', exact: true })
  await expect(again.getByRole('region', { name: 'Parser and board', exact: true })).toContainText('Write the parser')
  await expect(again.getByRole('region', { name: 'Shell', exact: true })).toContainText('Ship the shell')
  await expect(again).toContainText('both change what is read')
  await expect(page.getByRole('region', { name: 'What the ask changed' })).toContainText(
    'Snapshot “Related code, Nov 28”, saved at',
  )
})
