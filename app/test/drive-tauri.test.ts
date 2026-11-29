import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, expect, test, vi } from 'vitest'

const invoke = vi.hoisted(() => vi.fn())
const listen = vi.hoisted(() => vi.fn())
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen }))

import { DriveFailure } from '../src/dev/drive/types.ts'
import { DRIVE_EVENT, READY_ID, REPLY_COMMAND, connect } from '../src/dev/drive/tauri.ts'

// The driver's line to the shell (ts-0225-sz): the event a call arrives on and the command that answers it.

beforeEach(() => {
  invoke.mockReset()
  invoke.mockResolvedValue(undefined)
  listen.mockReset()
  listen.mockResolvedValue(() => {})
})

const deliver = (payload: object) => listen.mock.calls[0]![1]({ payload })
const replies = () => invoke.mock.calls.map((call) => call[1] as Record<string, unknown>)
const settled = () => vi.waitFor(() => expect(invoke.mock.calls.length).toBeGreaterThan(1))

test('listens on the drive event and then says the driver listens, with id 0', async () => {
  await connect({ handle: async () => null })
  expect(listen.mock.calls[0]![0]).toBe(DRIVE_EVENT)
  expect(invoke).toHaveBeenCalledWith(REPLY_COMMAND, { id: READY_ID })
  expect(READY_ID).toBe(0)
  expect(listen.mock.invocationCallOrder[0]!).toBeLessThan(invoke.mock.invocationCallOrder[0]!)
})

test('a call goes to the handler by its short name and params, and its result goes back with its id', async () => {
  const handle = vi.fn().mockResolvedValue({ ok: 1 })
  await connect({ handle })
  deliver({ id: 7, method: 'click', params: { ref: 'e1' } })
  await settled()
  expect(handle).toHaveBeenCalledWith('click', { ref: 'e1' })
  expect(replies()[1]).toEqual({ id: 7, result: { ok: 1 } })
})

test('a failure goes back with its kind and message, and an error that is no failure is `failed`', async () => {
  const handle = vi
    .fn()
    .mockRejectedValueOnce(new DriveFailure('no_match', 'nothing visible matches role button'))
    .mockRejectedValueOnce(new Error('exploded'))
  await connect({ handle })
  deliver({ id: 1, method: 'click', params: {} })
  await vi.waitFor(() => expect(invoke.mock.calls.length).toBe(2))
  deliver({ id: 2, method: 'click', params: {} })
  await vi.waitFor(() => expect(invoke.mock.calls.length).toBe(3))
  expect(replies()[1]).toEqual({ id: 1, error: { kind: 'no_match', message: 'nothing visible matches role button' } })
  expect(replies()[2]).toEqual({ id: 2, error: { kind: 'failed', message: 'exploded' } })
})

test('two calls at once are answered each with its own id', async () => {
  let release: (value: unknown) => void = () => {}
  const handle = vi
    .fn()
    .mockImplementationOnce(() => new Promise((resolve) => (release = resolve)))
    .mockResolvedValueOnce('second')
  await connect({ handle })
  deliver({ id: 1, method: 'wait_for', params: {} })
  deliver({ id: 2, method: 'snapshot', params: {} })
  await vi.waitFor(() => expect(invoke.mock.calls.length).toBe(2))
  expect(replies()[1]).toEqual({ id: 2, result: 'second' })
  release('first')
  await vi.waitFor(() => expect(invoke.mock.calls.length).toBe(3))
  expect(replies()[2]).toEqual({ id: 1, result: 'first' })
})

test('the names are the ones the shell uses', () => {
  const rust = readFileSync(join(import.meta.dirname, '..', 'src-tauri', 'src', 'drive.rs'), 'utf8')
  expect(rust).toContain(`pub const EVENT: &str = "${DRIVE_EVENT}";`)
  expect(rust).toContain(`pub const REPLY_COMMAND: &str = "${REPLY_COMMAND}";`)
  expect(rust).toContain(`pub const READY_ID: u64 = ${READY_ID};`)
})
