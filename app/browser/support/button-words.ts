// The words of a button (note 103): every button names a verb and a noun, except Cancel, Close and Retry. This reads
// the accessible name of each button in a part of the page (its aria-label, else its text) and returns the one-word
// ones. A test passes it a locator for the page's main part, a tab or a window, and expects an empty list. A tab is not
// a button (it names a place, like Boards and Settings in the frame's header, which is outside the main part).
import { type Locator } from '@playwright/test'

export const ONE_WORD_OK = ['Cancel', 'Close', 'Retry']

/** The accessible names of the buttons under `scope`, one word each, that the rule does not allow. */
export async function oneWordButtons(scope: Locator): Promise<string[]> {
  const names = await scope.evaluate((root) =>
    [...root.querySelectorAll('button:not([role="tab"]), [role="button"]')].map(
      (button) => (button.getAttribute('aria-label') ?? button.textContent ?? '').replace(/\s+/g, ' ').trim(),
    ),
  )
  return names.filter((name) => name.split(' ').length < 2 && !ONE_WORD_OK.includes(name))
}

/** How many buttons `scope` holds, so a pass over an empty part cannot pass for the right reason. */
export function countButtons(scope: Locator): Promise<number> {
  return scope.evaluate((root) => root.querySelectorAll('button, [role="button"]').length)
}
