// A request answered in the Queue's list, in Chrome over a fake owner (ts-0531-qa). Two runs wait: the page follows
// the newer one, so the older one's request is in the list.
import { type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'
import { showQueue } from './support/pages.ts'

const fail = (page: Page, method: string, words: string | null) =>
  page.evaluate(([m, w]) => window.collideFake.fail(m!, w!), [method, words] as const)
const listed = (page: Page) => page.getByRole('listitem').filter({ hasText: 'cargo fetch --locked' })

async function openQueue(openFake: (world: string) => Promise<Page>) {
  const page = await openFake('two-asks')
  await showQueue(page)
  await expect(listed(page)).toBeVisible()
  return page
}

test('a listed request is answered where it is, and says it was taken there', async ({ openFake }) => {
  const page = await openQueue(openFake)
  await listed(page).getByRole('button', { name: 'Allow the request once' }).click()
  await expect(listed(page)).toHaveCount(0)
  await expect(page.getByText('Allowed once. The agent carries on.')).toBeVisible()
  await expect(page.getByText('pnpm test')).toBeVisible()
  await expect.poll(() => page.evaluate(() => window.collideFake.callsTo('queue.answer'))).toEqual([
    { item: 'q-1', answer: { type: 'permission', reply: { type: 'allow' } } },
  ])
})

test('an answer that fails says why on its card, which can be answered again', async ({ openFake }) => {
  const page = await openQueue(openFake)
  await fail(page, 'queue.answer', 'The agent is gone.')
  await listed(page).getByRole('button', { name: 'Deny the request' }).click()
  await expect(listed(page).getByRole('alert')).toContainText('The agent is gone.')
  await fail(page, 'queue.answer', null)
  await listed(page).getByRole('button', { name: 'Deny the request' }).click()
  await expect(listed(page)).toHaveCount(0)
  await expect(page.getByText('Denied. The agent is told no, and the run goes on.')).toBeVisible()
})

test('a run that cannot be opened says why on its card, then opens', async ({ openFake }) => {
  const page = await openQueue(openFake)
  await fail(page, 'run.get', 'The daemon did not answer.')
  await listed(page).getByRole('button', { name: 'Open the run' }).click()
  await expect(listed(page).getByRole('alert')).toContainText('The daemon did not answer.')
  await fail(page, 'run.get', null)
  await listed(page).getByRole('button', { name: 'Open the run' }).click()
  // The run it opened is the page's own card now, and the other run's request takes its place in the list.
  await expect(page.getByRole('listitem').filter({ hasText: 'pnpm test' })).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
})
