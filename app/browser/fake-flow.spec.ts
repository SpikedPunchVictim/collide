// The chips of the task flow on the cards of the Tasks page, in Chrome over a fake owner (ts-0280-sf; notes 89 to 96 of
// the board mock). The page plays the `tasks-flow` world of `test/support/worlds.ts`; a chip is read as a person reads
// it, by its words, and its tone is the attribute the style reads.
import { type Locator, type Page } from '@playwright/test'
import { expect, test } from './support/fixtures.ts'

/** A card on the board, found by its title: a drawer's links carry the same words, so a card is found by what it is. */
function card(page: Page, title: string) {
  return page.locator('[data-card]', { hasText: title })
}

/** The chip of a card with these words in it. */
function chip(page: Page, title: string, words: string): Locator {
  return card(page, title).locator('[data-slot="badge"]', { hasText: words })
}

async function openFlow(openFake: (world: string) => Promise<Page>): Promise<Page> {
  const page = await openFake('tasks-flow')
  await expect(card(page, 'Plain task')).toBeVisible()
  await page.getByRole('button', { name: /^Done\s*8$/ }).click()
  await page.getByRole('button', { name: /^Dropped\s*3$/ }).click()
  await expect(card(page, 'Done, carries open work')).toBeVisible()
  return page
}

test('Waiting on you shows on a card in review, in the warning tone, with the whole of the text in its title', async ({
  openFake,
}) => {
  const page = await openFlow(openFake)
  const waiting = chip(page, 'Waits on a person', 'Waiting on you:')
  await expect(waiting).toHaveAttribute('data-tone', 'warning')
  await expect(waiting).toHaveAttribute('title', /^Waiting on you: Pick the header colour .* then merge it$/)
  // The clears text is clipped to the card, and the chip stays inside it.
  const inside = await waiting.evaluate((each) => {
    const box = each.getBoundingClientRect()
    const cardBox = each.closest('[data-card]')!.getBoundingClientRect()
    const clip = each.lastElementChild as HTMLElement
    return { within: box.right <= cardBox.right, clipped: clip.scrollWidth > clip.clientWidth }
  })
  expect(inside).toEqual({ within: true, clipped: true })
})

test('a wait on an agent and a wait outside are neutral, and a wait left on an active task shows none', async ({
  openFake,
}) => {
  const page = await openFlow(openFake)
  await expect(chip(page, 'Waits on an agent', 'Waiting on an agent:')).toHaveAttribute('data-tone', 'neutral')
  await expect(chip(page, 'Waits on outside', 'Waiting outside:')).toHaveAttribute('data-tone', 'neutral')
  await expect(card(page, 'Wait left on an active task')).toBeVisible()
  await expect(card(page, 'Wait left on an active task').locator('[data-slot="badge"]')).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'Active', exact: true }).getByText('Waiting on you')).toHaveCount(0)
})

test('the done cards say what they carry and what they leave out, and a clean one says nothing', async ({
  openFake,
}) => {
  const page = await openFlow(openFake)
  await expect(chip(page, 'Done, carries open work', 'Carries 2 open')).toHaveAttribute('data-tone', 'info')
  await expect(chip(page, 'Done, work left out', '3 not done, not carried')).toHaveAttribute('data-tone', 'warning')
  await expect(card(page, 'Done, left out by design').locator('[data-slot="badge"]')).toHaveCount(0)
  // Carried work does not move the card: it is still in Done.
  const done = page.getByRole('region', { name: 'Done', exact: true })
  await expect(done.locator('[data-card]', { hasText: 'Done, carries open work' })).toBeVisible()
})

test('a reopened card, a fold and a supersede each say so, in words', async ({ openFake }) => {
  const page = await openFlow(openFake)
  const reopened = chip(page, 'Reopened with a reason', 'Reopened')
  await expect(reopened).toHaveAttribute('title', 'Reopened: The fix broke the build')
  await expect(chip(page, 'Reopened, no reason', 'Reopened')).toHaveAttribute('title', 'Reopened: no reason given')
  await expect(chip(page, 'Folded into another', 'Folded into 9011-kk')).toBeVisible()
  await expect(chip(page, 'Superseded by another', 'Superseded by 9013-mm')).toBeVisible()
  await expect(card(page, 'Plain task').locator('[data-slot="badge"]')).toHaveCount(0)
})

test('a wait is drawn before the Waits on chip of a blocker', async ({ openFake }) => {
  const page = await openFlow(openFake)
  const words = await card(page, 'Waits on you and on a blocker').locator('[data-slot="badge"]').allInnerTexts()
  expect(words.map((each) => each.replace(/\s+/g, ' ').trim())).toEqual(['Waiting on you: Say yes', 'Waits on 1'])
})
