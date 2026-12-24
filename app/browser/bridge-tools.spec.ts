// A `tools/call` through the shell to the real page (ts-0202-ab): the bridge hosts the shell's UI-tools endpoint as the
// app does, a client posts JSON-RPC to it with the endpoint token, and the page answers with the reducer's reply. The
// repository is the Tasks page's own (`support/octo-board.ts`), so the page reads a real daemon. Nothing launches an
// agent: the client here is the test, which is what an external MCP client is (0.7).
import { expect, test } from './support/fixtures.ts'
import { WITHIN, fill, openBoard, start } from './support/octo-board.ts'

interface ToolResult {
  readonly isError?: boolean
  readonly content: Array<{ type: string; text: string }>
}

const text = (result: ToolResult) => result.content[0]?.text ?? ''

test('tools/list names the five tools, and a tools/call gets the reducer answer from the page', async ({
  startWorld,
  openPage,
}) => {
  const world = await start(startWorld)
  fill(world)
  await openBoard(world)
  const page = await openPage(world)
  // The page has read the board, so its tasks are what a call is checked against.
  await expect(page.getByRole('button', { name: /Write the parser/ })).toBeVisible({ timeout: WITHIN })
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible()

  const listed = await world.mcp<{ tools: Array<{ name: string }> }>('tools/list')
  expect(listed.tools.map((tool) => tool.name)).toEqual(['query', 'set_view', 'show_groups', 'highlight', 'open'])

  // A query reads the tasks the page holds, and changes nothing on screen.
  const queried = await world.mcp<ToolResult>('tools/call', {
    name: 'query',
    arguments: { subject: 'tasks', filter: { status: ['ready'] } },
  })
  expect(queried.isError).toBeFalsy()
  const rows = JSON.parse(text(queried)).rows as Array<{ title: string; status: string }>
  expect(rows.map((row) => row.title)).toContain('Write the parser')
  expect(rows.every((row) => row.status === 'ready')).toBe(true)
  await expect(page.getByRole('button', { name: /Design the board/ })).toBeVisible()

  // A set_view is applied to the page: the filter bar shows it as a chip, and the Tasks page narrows to it.
  const set = await world.mcp<ToolResult>('tools/call', {
    name: 'set_view',
    arguments: { surface: 'tasks', title: 'Ready only', filter: { status: ['ready'] } },
  })
  expect(set.isError).toBeFalsy()
  expect(text(set)).toMatch(/^Done\. set_view: tasks filter status in \["ready"\]\. The person can undo it\.$/)
  await expect(page.getByRole('button', { name: 'Status: ready. Remove this filter' })).toBeVisible()
  await expect(page.getByRole('button', { name: /Write the parser/ })).toBeVisible()
  await expect(page.getByRole('button', { name: /Design the board/ })).toHaveCount(0)

  // A refusal is the reducer's words, and the screen is as it was.
  const refused = await world.mcp<ToolResult>('tools/call', {
    name: 'set_view',
    arguments: { surface: 'tracks', title: 'Runs', sort: { by: 'total', dir: 'desc' } },
  })
  expect(refused.isError).toBe(true)
  expect(text(refused)).toBe('Error: surface "tracks" is not one set_view takes: runs are on the Overview, which the person opens; supported: tasks')
  await expect(page.getByRole('button', { name: 'Status: ready. Remove this filter' })).toBeVisible()
  await expect(page.getByRole('button', { name: /Write the parser/ })).toBeVisible()
})
