// A run's follow-ups on the review card in Chrome over a fake owner (ts-0240-fu): the list with each description, Keep
// in the plan, and the question Accept asks while a private follow-up is not kept. What the client called is read back
// from the fake (`window.collideFake`), as `fake-budget.spec.ts` does.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

function callsTo(page: Page, method: string): Promise<unknown[]> {
  return page.evaluate((name) => window.collideFake.callsTo(name), method)
}

async function openLoopPage(openFake: (world: string) => Promise<Page>) {
  const page = await openFake('run-follow-ups')
  await page.keyboard.press('3')
  await page.getByRole('button', { name: 'Open the Loop page' }).click()
  await expect(page.getByRole('combobox', { name: 'Repository' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Follow-ups (3)' })).toBeVisible()
  return page
}

const move = (id: string) => ({ board: 'b-alpha', apply: { op: 'move', id, version: `v-${id.slice(5)}` } })
const accepted = [{ item: 'q-review', answer: { type: 'accept' } }]
const keepButtons = (page: Page) => page.getByRole('button', { name: 'Keep in the plan' })

test('the review card lists each follow-up with its description and where it is', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  const list = page.getByRole('list', { name: 'Follow-ups' })
  await expect(list.getByRole('listitem')).toHaveCount(3)
  await expect(list).toContainText('The parser drops a comma')
  await expect(list).toContainText('Stop the parser dropping a comma.')
  await expect(list).toContainText('Plain words with no heading.')
  await expect(list).toContainText('Say what each flag does.')
  await expect(keepButtons(page)).toHaveCount(2)
  await expect(list).toContainText('Comes with Accept')
})

test('Keep in the plan moves the item, the line says it is not committed, and Accept then asks nothing', async ({
  openFake,
}) => {
  const page = await openLoopPage(openFake)
  await keepButtons(page).first().click()
  await expect(page.getByText('It is not committed.')).toHaveCount(1)
  await keepButtons(page).first().click()
  await expect(page.getByText('It is not committed.')).toHaveCount(2)
  await expect(keepButtons(page)).toHaveCount(0)
  expect(await callsTo(page, 'task.apply')).toEqual([move('plan:ts-0301-bb'), move('plan:ts-0303-dd')])
  await page.getByRole('button', { name: 'Accept the run', exact: true }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toEqual(accepted)
  await expect(page.getByText('This run filed')).toHaveCount(0)
})

test('Accept with a private follow-up asks, and Cancel makes no call', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  await page.getByRole('button', { name: 'Accept the run', exact: true }).click()
  await expect(page.getByText('This run filed 2 follow-ups that are not in your plan.')).toBeVisible()
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect(page.getByText('This run filed')).toHaveCount(0)
  expect(await callsTo(page, 'queue.answer')).toEqual([])
  expect(await callsTo(page, 'task.apply')).toEqual([])
})

test('"Accept, leave them private" accepts and keeps nothing', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  await page.getByRole('button', { name: 'Accept the run', exact: true }).click()
  await page.getByRole('button', { name: 'Accept the run, leave the follow-ups private' }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toEqual(accepted)
  expect(await callsTo(page, 'task.apply')).toEqual([])
})

test('"Keep them and accept" keeps both, then accepts, and the calls carry the ids', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  await page.getByRole('button', { name: 'Accept the run', exact: true }).click()
  await page.getByRole('button', { name: 'Keep the follow-ups and accept the run' }).click()
  await expect.poll(() => callsTo(page, 'queue.answer')).toEqual(accepted)
  expect(await callsTo(page, 'task.apply')).toEqual([move('plan:ts-0301-bb'), move('plan:ts-0303-dd')])
})

test('Discard says the private follow-ups stay private and the branch\'s plan item goes', async ({ openFake }) => {
  const page = await openLoopPage(openFake)
  await page.getByRole('button', { name: 'Discard the run' }).click()
  await expect(page.getByText('Follow-ups it filed stay private')).toBeVisible()
  await expect(page.getByText('Plan items on its branch are deleted with it.')).toBeVisible()
  expect(await callsTo(page, 'queue.answer')).toEqual([])
})
