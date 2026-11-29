// The driver's line to the shell (ts-0225-sz): the shell sends each call as the event `collide:drive`, with an id, and
// the page answers with the command `drive_reply` and that id. The first answer, with id 0, says that the driver
// listens: the shell sends nothing before it, and a reload of the page makes it wait for the next one.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { DriveFailure } from './types.ts'

/** The event the shell sends calls on. `app/src-tauri/src/drive.rs` has the same name; a test keeps the two equal. */
export const DRIVE_EVENT = 'collide:drive'

/** The command the page answers with. `app/src-tauri/src/drive.rs` has the same name; a test keeps the two equal. */
export const REPLY_COMMAND = 'drive_reply'

/** The id of the "my driver listens" answer. */
export const READY_ID = 0

interface Call {
  id: number
  method: string
  params: unknown
}

/** What answers a call: the driver. */
export interface Handler {
  handle(method: string, params: unknown): Promise<unknown>
}

/** Listens for the shell's calls, answers each one, and then says the driver listens. */
export async function connect(handler: Handler): Promise<() => void> {
  const stop = await listen<Call>(DRIVE_EVENT, (event) => {
    const { id, method, params } = event.payload
    void answer(handler, id, method, params)
  })
  await invoke(REPLY_COMMAND, { id: READY_ID })
  return stop
}

async function answer(handler: Handler, id: number, method: string, params: unknown) {
  try {
    const result = await handler.handle(method, params)
    await invoke(REPLY_COMMAND, { id, result: result ?? null })
  } catch (failure) {
    const kind = failure instanceof DriveFailure ? failure.kind : 'failed'
    const message = failure instanceof Error ? failure.message : String(failure)
    await invoke(REPLY_COMMAND, { id, error: { kind, message } }).catch(() => {})
  }
}
