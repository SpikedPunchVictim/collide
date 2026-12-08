// The body of a GitHub issue in Chrome over a fake owner (ts-0176-ds; plan 0.9, "The webview shows untrusted text";
// 0.10, GitHub). Anyone who can open an issue writes its body, so it is the most hostile text the drawer shows. The
// page runs under the built app's content security policy, as `fake-hostile.spec.ts` does, and the `github-hostile`
// world lists one issue of the `github` source whose body is the hostile text (`test/support/hostile.ts`): raw HTML,
// a `javascript:` link, a `file:` link and an image from another host. It must show as text and load, run and open
// nothing.
import { type Page } from '@playwright/test'
import { ELSEWHERE, PWNED } from '../test/support/hostile.ts'
import { expect, test } from './support/fixtures.ts'

const WORLD = 'github-hostile'

test('the body of a GitHub issue shows as text in the drawer, and nothing leaves the page or runs', async ({
  openFake,
}) => {
  const requests: string[] = []
  const dialogs: string[] = []
  const policyErrors: string[] = []
  const page: Page = await openFake(WORLD, (made) => {
    made.on('request', (request) => requests.push(request.url()))
    made.on('dialog', (dialog) => {
      dialogs.push(dialog.message())
      void dialog.dismiss()
    })
    made.on('console', (message) => {
      if (/Content Security Policy/i.test(message.text())) policyErrors.push(message.text())
    })
  })
  const origin = new URL(page.url()).origin
  await page.locator('[data-card]', { hasText: 'A hostile issue' }).click()
  const drawer = page.getByRole('complementary', { name: 'Task drawer' })
  await expect(drawer.getByRole('heading', { level: 2, name: 'A hostile issue' })).toBeVisible()
  await expect(drawer.getByRole('heading', { level: 4, name: 'Steps' })).toBeVisible()

  // Raw HTML is text, and a refused link is text with the reason.
  await expect(drawer).toContainText("<script>window.__pwned = 'script'</script>")
  await expect(drawer).toContainText('(link not opened: javascript: links are never opened)')
  await expect(drawer).toContainText('(link not opened: file: links are never opened)')
  await expect(drawer).toContainText(`[image not loaded: tracking pixel, from ${ELSEWHERE}/pixel.png]`)
  await expect(drawer.getByRole('button', { name: 'script link' })).toHaveCount(0)

  // The drawer holds no script, image, frame or form that the text made.
  const made = await drawer.evaluate((each) => ({
    scripts: each.querySelectorAll('script').length,
    images: each.querySelectorAll('img').length,
    frames: each.querySelectorAll('iframe, object, embed, form').length,
  }))
  expect(made).toEqual({ scripts: 0, images: 0, frames: 0 })

  // Nothing was fetched from beyond the page's own origin, no dialog opened, no payload ran, and the policy
  // refused nothing.
  expect(requests.filter((url) => !url.startsWith(origin) && !url.startsWith('data:'))).toEqual([])
  expect(dialogs).toEqual([])
  expect(await page.evaluate((flag) => (window as unknown as Record<string, unknown>)[flag], PWNED)).toBeUndefined()
  expect(policyErrors).toEqual([])
})
