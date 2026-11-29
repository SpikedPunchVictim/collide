// The page driver, started (ts-0225-sz). The entries of the page load this file only when the build's flag
// `__COLLIDE_DEV_DRIVE__` is on, and the flag is on only for `vite dev` started with `COLLIDE_DEV_DRIVE=1` (which
// `pnpm look start --app` sets) and for the bridge page of the browser tests. A plain `vite build` leaves the flag
// off, the bundler drops the import, and `app/test/drive-build.test.ts` fails if the marker below is in that output.
import { keepConsole } from './console.ts'
import { createDriver } from './driver.ts'
import { domEnv } from './dom.ts'
import { connect } from './tauri.ts'

/** A string that is in a build only when this file is. */
export const DRIVE_MARKER = 'collide-dev-drive-marker-7c1f0b9e'

function makeDriver() {
  const take = keepConsole(window as never)
  console.info(`${DRIVE_MARKER}: the page driver is on`)
  return createDriver(domEnv, { console: take })
}

/** In the shell: answers the calls the shell sends. */
export async function startShellDrive(): Promise<void> {
  await connect(makeDriver())
}

/** What the bridge page gives a browser test, in place of the shell's event and command. */
export interface BridgeDrive {
  call(method: string, params?: unknown): Promise<unknown>
}

/** In the bridge page: `window.__collideDrive.call(method, params)`, for the Playwright spec. */
export function startBridgeDrive(): void {
  const driver = makeDriver()
  const bridge: BridgeDrive = { call: (method, params) => driver.handle(method, params ?? {}) }
  ;(window as unknown as { __collideDrive: BridgeDrive }).__collideDrive = bridge
}
