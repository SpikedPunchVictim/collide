// The ask box and the chip in Chrome over a fake owner (ts-0203-xn): the box, its lines, Cancel, the failure texts
// and the red dot, the chip with Undo and Save as a view, the ring on marked tasks and the flag about reads. The test
// plays the daemon: it pushes the ask's stream and the agent's tool calls, and the page answers as the window does.
// What is on the page is read by role and name. The same ask through a real daemon is `bridge-ask.spec.ts`.
import { type Page } from '@playwright/test'
import { onDay } from './support/day.ts'
import { expect, test } from './support/fixtures.ts'

const card = (page: Page, title: string) => page.locator('[data-card]', { hasText: title })
const askButton = (page: Page) => page.getByRole('button', { name: /^(Ask|Asking…)/ }).first()
const box = (page: Page) => page.getByRole('dialog', { name: 'Ask an agent' })
const tryButton = (page: Page) => box(page).getByRole('button', { name: 'Try an example', exact: true })
const examples = (page: Page) => page.getByRole('dialog', { name: 'Examples to try' })
const chip = (page: Page) => page.getByRole('region', { name: 'What the ask changed' })

const FINISHED = { end: { type: 'finished' }, cost: { type: 'not_reported' }, quality: 'unreported' }
const GROUPS = [{ name: 'Same file', ids: ['plan:ts-0001-aa', 'plan:ts-0002-bb'], reason: 'both change the parser' }]

/** Opens the box, types the request and sends it. Gives the id the window made for the ask. */
async function ask(page: Page, request: string): Promise<string> {
  await askButton(page).click()
  await box(page).getByLabel('Ask', { exact: true }).fill(request)
  await box(page).getByRole('button', { name: 'Ask the agent', exact: true }).click()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('ask.start').length)).toBe(1)
  return page.evaluate(() => (window.collideFake.callsTo('ask.start')[0] as { ask: string }).ask)
}

let requests = 0

/** The agent calls a tool, and the page's answer is waited for. */
async function callTool(page: Page, caller: string, name: string, args: unknown) {
  requests += 1
  const before = await page.evaluate(() => window.collideFake.callsTo('ui_tools.reply').length)
  const params = {
    requestId: `r${requests}`,
    caller,
    deadline: Date.now() + 60_000,
    message: { jsonrpc: '2.0', id: requests, method: 'tools/call', params: { name, arguments: args } },
  }
  await page.evaluate((each) => window.collideFake.push('ui_tools.request', each), params)
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('ui_tools.reply').length)).toBe(before + 1)
}

const stream = (page: Page, method: 'ask.event' | 'ask.outcome', params: unknown) =>
  page.evaluate(([name, each]) => window.collideFake.push(name as string, each), [method, params] as const)

const said = (page: Page, id: string, text: string) =>
  stream(page, 'ask.event', { ask: id, event: { type: 'message', text } })

const read = (page: Page, id: string, kind: 'read' | 'search', tool: string) =>
  stream(page, 'ask.event', {
    ask: id,
    event: { type: 'tool_call', id: tool, kind, tool, input: { file_path: 'a.rs' } },
  })

const end = (page: Page, id: string, outcome: unknown = FINISHED) => stream(page, 'ask.outcome', { ask: id, outcome })

test('the box names the agent the settings pick, offers examples, and has no picker', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await askButton(page).click()
  await expect(box(page)).toContainText('claude-haiku (Claude Code, haiku)')
  await expect(box(page)).toContainText("It can read and search this board's folder; it cannot write or run commands.")
  await expect(box(page)).toContainText('each ask starts fresh')
  await expect(tryButton(page)).toBeVisible()
  await expect(page.getByRole('button', { name: 'tasks that would change the same files' })).toHaveCount(0)
  await expect(box(page).getByRole('combobox')).toHaveCount(0)
})

test('an idle box warns, with the date, that its agent was acknowledged as not confined', async ({ openFake }) => {
  const page = await openFake('tasks-ask-red', onDay(2026, 11, 29))
  await expect(card(page, 'Write the parser')).toBeVisible()
  await askButton(page).click()
  await expect(box(page)).toContainText(
    'claude-haiku is not confined: its own settings let it write and run commands. ' +
      'You acknowledged this Yesterday.',
  )
  await expect(box(page)).not.toContainText('it cannot write or run commands')
})

const agentsButton = (page: Page) => box(page).getByRole('button', { name: 'Open the agents…' })
const settingsPage = (page: Page) => page.getByLabel('Settings', { exact: true })
const settingsTab = (page: Page, name: string) => page.getByRole('tab', { name })

test('a refusal has Agents…, which shuts the box and opens Settings on Agents (ts-0286-mn)', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask-unacknowledged')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await askButton(page).click()
  await expect(box(page)).toContainText('Acknowledge it in Agents before you ask.')
  await agentsButton(page).click()
  await expect(box(page)).toHaveCount(0)
  await expect(settingsPage(page)).toBeVisible()
  await expect(settingsTab(page, 'Agents')).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeFocused()
})

test('Agents… shows Agents again after the person moved to another tab, and the gear opens General', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask-red')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await askButton(page).click()
  await expect(agentsButton(page)).toBeVisible()
  await agentsButton(page).click()
  await expect(settingsTab(page, 'Agents')).toHaveAttribute('aria-selected', 'true')
  await settingsTab(page, 'General').click()
  await expect(settingsTab(page, 'General')).toHaveAttribute('aria-selected', 'true')
  await askButton(page).click()
  await agentsButton(page).click()
  await expect(settingsTab(page, 'Agents')).toHaveAttribute('aria-selected', 'true')
  await page.getByRole('button', { name: 'Back to the board' }).click()
  await expect(settingsPage(page)).toHaveCount(0)
  await page.getByRole('button', { name: 'Settings' }).click()
  await expect(settingsTab(page, 'General')).toHaveAttribute('aria-selected', 'true')
})

test('an agent that is not red has no Agents… in its box', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await expect(card(page, 'Write the parser')).toBeVisible()
  await askButton(page).click()
  await expect(box(page)).toContainText('it cannot write or run commands')
  await expect(agentsButton(page)).toHaveCount(0)
})

test('an example is an ask, which goes out with the board, the agent and the words', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await askButton(page).click()
  await tryButton(page).click()
  await expect(tryButton(page)).toHaveAttribute('aria-expanded', 'true')
  await expect(examples(page).getByRole('button')).toHaveCount(5)
  await examples(page).getByRole('button', { name: 'which tasks touch settings?' }).click()
  await expect(examples(page)).toHaveCount(0)
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('ask.start').length)).toBe(1)
  const sent = await page.evaluate(() => window.collideFake.callsTo('ask.start')[0] as Record<string, string>)
  expect(sent).toMatchObject({ agent: 'claude-haiku', request: 'which tasks touch settings?' })
  expect(sent.board).toMatch(/\S/)
})

test('an example puts its words in the box, and the box shows them while the ask runs', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  await askButton(page).click()
  const input = box(page).getByLabel('Ask', { exact: true })
  await input.fill('words typed before')
  await tryButton(page).click()
  await examples(page).getByRole('button', { name: 'which tasks touch settings?' }).click()
  await expect(input).toHaveValue('which tasks touch settings?')
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('ask.start').length)).toBe(1)
  await expect(box(page)).toContainText('claude-haiku is working')
  await expect(input).toHaveValue('which tasks touch settings?')
  expect(await page.evaluate(() => window.collideFake.callsTo('ask.start').length), 'it asked once').toBe(1)
})

test('one line for each call, Cancel while it runs, and the failure with the agent words', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  const id = await ask(page, 'group these')
  await expect(box(page)).toContainText('claude-haiku is working')
  await expect(askButton(page)).toContainText('Asking…')
  await callTool(page, id, 'query', { subject: 'tasks' })
  await read(page, id, 'read', 'Read')
  const list = box(page).getByRole('list', { name: 'What the agent did' })
  await expect(list.getByRole('listitem')).toHaveCount(2)
  await expect(list).toContainText('query tasks: 7 rows')
  await expect(list).toContainText('Read a.rs')

  await said(page, id, 'I was stopped half way.')
  await box(page).getByRole('button', { name: 'Cancel' }).click()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('ask.cancel'))).toEqual([{ ask: id }])
  await end(page, id, { ...FINISHED, end: { type: 'cancelled' } })
  await expect(box(page).getByRole('status')).toContainText('cancelled')
  await expect(box(page)).toContainText("The agent's words, unverified")
  await expect(box(page)).toContainText('I was stopped half way.')
  // The box stays open, and the examples are offered again.
  await tryButton(page).click()
  await expect(examples(page).getByRole('button', { name: 'which tasks touch settings?' })).toBeVisible()
})

test('Escape closes the examples with nothing asked, and Try has the focus back; the box stays open', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask')
  await askButton(page).click()
  await tryButton(page).click()
  await expect(examples(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(examples(page)).toHaveCount(0)
  await expect(tryButton(page)).toHaveAttribute('aria-expanded', 'false')
  await expect(tryButton(page)).toBeFocused()
  await expect(box(page)).toBeVisible()
  expect(await page.evaluate(() => window.collideFake.callsTo('ask.start').length), 'nothing was asked').toBe(0)
})

test('an ask goes on with the box shut, and a failure then puts a red dot on the button until it is opened', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask')
  const id = await ask(page, 'group these')
  await page.keyboard.press('Escape')
  await expect(box(page)).toHaveCount(0)
  await expect(askButton(page)).toContainText('Asking…')
  await end(page, id, { ...FINISHED, end: { type: 'failed', text: 'agent error: the API answered with status 500' } })
  await expect(page.getByRole('img', { name: 'The last ask failed' })).toBeVisible()
  await askButton(page).click()
  await expect(box(page).getByRole('status')).toContainText('agent error: the API answered with status 500')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('img', { name: 'The last ask failed' })).toHaveCount(0)
})

test('an ask that finishes without changing the screen says so, and each ask starts fresh', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  const id = await ask(page, 'group these')
  await callTool(page, id, 'query', { subject: 'tasks' })
  await end(page, id)
  await expect(box(page).getByRole('status')).toContainText(
    'the agent finished without changing the screen (1 tool call, none changed anything)',
  )
  await expect(chip(page)).toHaveCount(0)
})

test('a change closes the box and leaves the chip, which says what changed, who asked, and Undo takes it back', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask')
  await expect(card(page, 'Build the Tasks page')).toBeVisible()
  const id = await ask(page, 'only the ready tasks, by title')
  await callTool(page, id, 'set_view', {
    surface: 'tasks',
    title: 'Ready by title',
    filter: { status: ['ready'] },
    sort: { by: 'title', dir: 'asc' },
  })
  await said(page, id, 'Showing what is ready.')
  await end(page, id)
  await expect(box(page)).toHaveCount(0)
  await expect(chip(page)).toBeVisible()
  await expect(chip(page)).toContainText('set_view: tasks')
  await expect(chip(page)).toContainText('Ready by title')
  await expect(chip(page)).toContainText("The agent's words, unverified")
  await expect(chip(page)).toContainText('Showing what is ready.')
  await expect(chip(page)).toContainText('claude-haiku (haiku)')
  await expect(chip(page)).toContainText('“only the ready tasks, by title”')
  await expect(chip(page)).toContainText('layout.sort: title asc')
  await expect(card(page, 'Build the Tasks page')).toHaveCount(0)

  await chip(page).getByRole('button', { name: 'Undo the view' }).click()
  await expect(chip(page)).toHaveCount(0)
  await expect(card(page, 'Build the Tasks page')).toBeVisible()
})

test('the closing words on the chip are markdown: a list shows as a list, with the badge before it', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask')
  await expect(card(page, 'Build the Tasks page')).toBeVisible()
  const id = await ask(page, 'only the ready tasks, by title')
  await callTool(page, id, 'set_view', { surface: 'tasks', title: 'Ready by title', filter: { status: ['ready'] } })
  await said(page, id, 'Showing **two** things:\n\n- the ready tasks\n- by `title`')
  await end(page, id)
  await expect(chip(page)).toContainText("The agent's words, unverified")
  await expect(chip(page).getByRole('listitem')).toHaveText(['the ready tasks', 'by title'])
  await expect(chip(page).locator('strong')).toHaveText('two')
  await expect(chip(page).locator('code')).toHaveText('title')
})

test('a change the person makes after it ends the Undo, and the chip stays', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  const id = await ask(page, 'only the ready tasks')
  await callTool(page, id, 'set_view', { surface: 'tasks', title: 'Ready', filter: { status: ['ready'] } })
  await end(page, id)
  await expect(chip(page).getByRole('button', { name: 'Undo the view' })).toBeVisible()
  await page.getByRole('searchbox', { name: 'Search tasks' }).fill('parser')
  await expect(chip(page)).toContainText('Undo ended: you changed the view')
  await expect(chip(page).getByRole('button', { name: 'Undo the view' })).toHaveCount(0)
})

test('Save as a view asks for a name and saves the change as a view of the person, which then shows the Tasks page', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask')
  const id = await ask(page, 'ready tasks by title')
  await callTool(page, id, 'set_view', {
    surface: 'tasks',
    title: 'Ready by title',
    filter: { status: ['ready'] },
    sort: { by: 'title', dir: 'asc' },
    group_by: 'category',
  })
  await end(page, id)
  await chip(page).getByRole('button', { name: 'Save as a view…' }).click()
  const popover = page.getByRole('dialog', { name: 'Save as a view' })
  await popover.getByLabel('View name').fill('Ready by title')
  await popover.getByRole('button', { name: 'Save view' }).click()
  await expect(chip(page)).toContainText('Saved as a view: Ready by title')
  const saved = await page.evaluate(() => window.collideFake.callsTo('task.save_view'))
  expect(saved).toHaveLength(1)
  expect(saved[0]).toMatchObject({
    target: 'personal',
    view: {
      name: 'Ready by title',
      where: 'status in ["ready"]',
      layout: { groupBy: 'category', sort: { by: 'title', dir: 'asc' } },
    },
  })
})

test('Undo stays after Save as a view, puts the screen back as it was, and the view stays saved and listed', async ({
  openFake,
}) => {
  const page = await openFake('tasks-ask')
  await expect(card(page, 'Build the Tasks page')).toBeVisible()
  const id = await ask(page, 'only the ready tasks')
  await callTool(page, id, 'set_view', { surface: 'tasks', title: 'Ready', filter: { status: ['ready'] } })
  await end(page, id)
  await expect(card(page, 'Build the Tasks page')).toHaveCount(0)
  await chip(page).getByRole('button', { name: 'Save as a view…' }).click()
  const popover = page.getByRole('dialog', { name: 'Save as a view' })
  await popover.getByLabel('View name').fill('Ready only')
  await popover.getByRole('button', { name: 'Save view' }).click()
  await expect(chip(page)).toContainText('Saved as a view: Ready only')
  await expect(chip(page)).not.toContainText('Undo ended')
  await chip(page).getByRole('button', { name: 'Undo the view' }).click()
  await expect(chip(page)).toHaveCount(0)
  await expect(card(page, 'Build the Tasks page')).toBeVisible()
  await page.getByRole('button', { name: 'All tasks' }).click()
  const views = page.getByRole('dialog', { name: 'Views' })
  await expect(views.getByRole('button', { name: /^Ready only/ })).toContainText('yours')
  expect(await page.evaluate(() => window.collideFake.callsTo('task.save_view'))).toHaveLength(1)
})

test('marked tasks get a ring and nothing is hidden', async ({ openFake }) => {
  const page = await openFake('tasks-ask')
  const id = await ask(page, 'where do I start?')
  await callTool(page, id, 'highlight', { surface: 'tasks', ids: ['plan:ts-0001-aa'], title: 'Start here' })
  await end(page, id)
  await expect(chip(page)).toContainText('Start here')
  await expect(chip(page)).toContainText('nothing is hidden')
  await expect(card(page, 'Write the parser')).toHaveAttribute('data-marked', 'true')
  await expect(card(page, 'Build the Tasks page')).toBeVisible()
  await expect(card(page, 'Build the Tasks page')).not.toHaveAttribute('data-marked', 'true')
})

test.describe('the flag about reads on a lens', () => {
  const FLAG = 'No files were read in this ask.'

  test('a show_groups ask with no read says so, in amber', async ({ openFake }) => {
    const page = await openFake('tasks-ask')
    const id = await ask(page, 'tasks that would change the same files')
    await callTool(page, id, 'show_groups', { surface: 'tasks', title: 'Same files', groups: GROUPS })
    await end(page, id)
    await expect(chip(page)).toContainText('Lens')
    await expect(chip(page).getByRole('note')).toContainText(FLAG)
    await expect(chip(page).getByRole('note')).toContainText('These groups come from task text alone.')
  })

  for (const [kind, tool] of [
    ['read', 'Read'],
    ['search', 'Grep'],
    ['search', 'Glob'],
  ] as const) {
    test(`a ${tool} clears it`, async ({ openFake }) => {
      const page = await openFake('tasks-ask')
      const id = await ask(page, 'tasks that would change the same files')
      await read(page, id, kind, tool)
      await callTool(page, id, 'show_groups', { surface: 'tasks', title: 'Same files', groups: GROUPS })
      await end(page, id)
      await expect(chip(page)).toContainText('Same files')
      await expect(chip(page)).toContainText(kind === 'read' ? '1 file read' : '1 search')
      if (kind === 'search') await expect(chip(page)).not.toContainText('file read')
      await expect(chip(page)).not.toContainText(FLAG)
    })
  }

  test('a client outside the window says its reads are not visible', async ({ openFake }) => {
    const page = await openFake('tasks-ask')
    await expect(card(page, 'Write the parser')).toBeVisible()
    await callTool(page, 'external', 'show_groups', { surface: 'tasks', title: 'Theirs', groups: GROUPS })
    await expect(chip(page).getByRole('note')).toContainText("This client's reads are not visible to Collide.")
    await expect(chip(page)).toContainText('external client')
  })
})
