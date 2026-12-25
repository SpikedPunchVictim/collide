// A rename that waits on Windows, where a file or folder that another process has open can be neither replaced nor
// moved. A reader of this pack holds a file for a moment only. `host/src/os/windows/fs.rs` does the same.
import { rename as renameOnce } from 'node:fs/promises'
import { setTimeout as sleep } from 'node:timers/promises'

const WAIT_MS = 2_000
const HELD = ['EPERM', 'EACCES', 'EBUSY']

export async function rename(from: string, to: string): Promise<void> {
  const until = Date.now() + WAIT_MS
  for (let pause = 2; ; pause = Math.min(pause * 2, 100)) {
    try {
      return await renameOnce(from, to)
    } catch (error) {
      const held = process.platform === 'win32' && HELD.includes((error as NodeJS.ErrnoException).code ?? '')
      if (!held || Date.now() >= until) throw error
    }
    await sleep(pause)
  }
}
