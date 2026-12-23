// A folder opened from the board menu, or typed or chosen on the first-run page, is looked at before it is opened
// (ts-0194-qp): its checks are read and the first-run page shows them. Opening a folder from the menu while Settings
// is open leaves Settings once the look has an answer, so the first-run page shows (ts-0241-so): its checks, or the
// daemon's words when they could not be read, which Settings would otherwise hide.
import type { Check } from '../firstrun/model.ts'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'

/** What the window does as a folder is looked at. */
export interface LookPage {
  /** The folder is being looked at: the Tasks page shows the first-run page, with no checks yet. */
  begin(folder: string): void
  /** The checks came, whether they pass or not. */
  checked(folder: string, checks: readonly Check[]): void
  /** The checks could not be read. */
  refused(folder: string, problem: string): void
  /** Settings is closed, so the page that shows the folder is seen. */
  leaveSettings(): void
}

export async function lookAtFolder(owner: OwnerClient, path: string, page: LookPage): Promise<void> {
  const folder = path.trim()
  if (folder === '') return
  page.begin(folder)
  try {
    const { checks } = await owner.rpc('board.checks', { root: folder })
    page.checked(folder, checks)
  } catch (failure) {
    page.refused(folder, toOwnerError(failure).message)
  }
  page.leaveSettings()
}
