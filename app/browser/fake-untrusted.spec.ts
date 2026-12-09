// The mark of an untrusted task, on its card and in its drawer, in Chrome over a fake owner (ts-0301-qy; mock note
// 109). The `untrusted` world lists a draft item of a GitHub Project, three issues (by a COLLABORATOR, a CONTRIBUTOR
// and by no association) and a plan task. The daemon's own rule is the host tests'; this is what the window shows.
import { expect, test } from './support/fixtures.ts'

const FENCED = 'Its text reaches an agent only fenced as untrusted, and a run on it asks before every command.'
const DRAFT_WHY = `A draft item in a project has no author on record. ${FENCED}`
const OUTSIDE_WHY = `Opened by someone outside acme/shop. ${FENCED}`
const LOGINS = ['drafter-dana', 'maint-casey', 'outsider-sam', 'newcomer-pat']

test('a draft item, a contributor and an issue with no association show the mark on their cards', async ({
  openFake,
}) => {
  const page = await openFake('untrusted')
  for (const title of ['Rework the checkout copy', 'Cart total is wrong', 'Banner flickers']) {
    const card = page.locator('[data-card]', { hasText: title })
    await expect(card.getByText('Untrusted', { exact: true })).toBeVisible()
  }
})

test('a collaborator and a plan task show no mark on their cards', async ({ openFake }) => {
  const page = await openFake('untrusted')
  for (const title of ['Fix the cart total', 'Write the plan']) {
    const card = page.locator('[data-card]', { hasText: title })
    await expect(card).toBeVisible()
    await expect(card.getByText('Untrusted')).toHaveCount(0)
  }
})

test('the card says why in its tooltip, in the words of the drawer, with no login', async ({ openFake }) => {
  const page = await openFake('untrusted')
  const mark = (title: string) => page.locator('[data-card]', { hasText: title }).locator('[data-untrusted-mark]')
  await expect(mark('Rework the checkout copy')).toHaveAttribute('title', `Untrusted: ${DRAFT_WHY}`)
  await expect(mark('Cart total is wrong')).toHaveAttribute('title', `Untrusted: ${OUTSIDE_WHY}`)
  await expect(mark('Banner flickers')).toHaveAttribute('title', `Untrusted: ${OUTSIDE_WHY}`)
})

test('the drawer of a draft item shows the mark in its header and the line that says why', async ({ openFake }) => {
  const page = await openFake('untrusted')
  await page.locator('[data-card]', { hasText: 'Rework the checkout copy' }).click()
  const drawer = page.getByRole('complementary', { name: 'Task drawer' })
  await expect(drawer.getByRole('heading', { level: 2, name: 'Rework the checkout copy' })).toBeVisible()
  await expect(drawer.locator('header').getByText('Untrusted', { exact: true })).toBeVisible()
  await expect(drawer.getByRole('note')).toHaveText(`Untrusted. ${DRAFT_WHY}`)
})

test('the drawer of an issue by a contributor names the board repo, and no person', async ({ openFake }) => {
  const page = await openFake('untrusted')
  await page.locator('[data-card]', { hasText: 'Cart total is wrong' }).click()
  const drawer = page.getByRole('complementary', { name: 'Task drawer' })
  await expect(drawer.getByRole('note')).toHaveText(`Untrusted. ${OUTSIDE_WHY}`)
  for (const login of LOGINS) await expect(page.getByText(login)).toHaveCount(0)
})

test('the drawer of an issue with no association shows the mark', async ({ openFake }) => {
  const page = await openFake('untrusted')
  await page.locator('[data-card]', { hasText: 'Banner flickers' }).click()
  const drawer = page.getByRole('complementary', { name: 'Task drawer' })
  await expect(drawer.locator('header').getByText('Untrusted', { exact: true })).toBeVisible()
})

test('the drawer of a collaborator and of a plan task shows no mark and no line', async ({ openFake }) => {
  const page = await openFake('untrusted')
  for (const title of ['Fix the cart total', 'Write the plan']) {
    await page.locator('[data-card]', { hasText: title }).click()
    const drawer = page.getByRole('complementary', { name: 'Task drawer' })
    await expect(drawer.getByRole('heading', { level: 2, name: title })).toBeVisible()
    await expect(drawer.getByText('Untrusted')).toHaveCount(0)
    await expect(drawer.getByRole('note')).toHaveCount(0)
  }
})

test('the drawer header wraps in a narrow window: nothing spills past the drawer', async ({ openFake }) => {
  const page = await openFake('untrusted')
  await page.setViewportSize({ width: 560, height: 800 })
  await page.locator('[data-card]', { hasText: 'Rework the checkout copy' }).click()
  const drawer = page.getByRole('complementary', { name: 'Task drawer' })
  await expect(drawer.locator('header').getByText('Untrusted', { exact: true })).toBeVisible()
  const spill = await drawer.locator('header').evaluate((header) => {
    const edge = header.getBoundingClientRect().right
    return [...header.querySelectorAll('*')].filter((each) => each.getBoundingClientRect().right > edge + 1).length
  })
  expect(spill).toBe(0)
})
