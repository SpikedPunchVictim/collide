// A held `desk.sync` reply (ts-0498-hb): the daemon hands a focus over once.
import { describe, expect, test } from 'vitest'
import { startDeskSync } from '../src/desk/useDeskSync.ts'
import { FakeOwner } from '../src/owner/fake.ts'

const FOCUS = { op: 'clear' } as const

async function held(shownAfter: string) {
  const owner = new FakeOwner()
  let answer = () => {}
  owner.handle('desk.sync', () => new Promise((resolve) => (answer = () => resolve({ focus: FOCUS as never }))))
  let shown = 'b-alpha'
  const taken: string[] = []
  const stop = startDeskSync(owner, 'b-alpha', 'null', () => shown, (board) => taken.push(board))
  // What a change of the screen or of the board does: this sync is stopped while its reply is out.
  stop()
  shown = shownAfter
  answer()
  await new Promise((resolve) => setTimeout(resolve))
  return taken
}

describe('startDeskSync', () => {
  test('takes a focus that comes back after the screen changed', async () => {
    expect(await held('b-alpha')).toEqual(['b-alpha'])
  })

  test('drops a focus of a board the window has left', async () => {
    expect(await held('b-beta')).toEqual([])
  })
})
