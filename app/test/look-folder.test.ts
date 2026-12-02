import { describe, expect, test } from 'vitest'
import { lookAtFolder } from '../src/frame/look.ts'
import { OwnerError } from '../src/owner/index.ts'
import { CHECKS, firstRunWorld } from './support/first-run-world.ts'

// What opening a folder from the board menu does to the window (ts-0241-so): the folder is looked at, its checks come,
// and Settings is left once they have. The clicks themselves are Chrome's: `browser/fake-settings.spec.ts`.

/** A page that writes what it was told, in order. */
function recorder() {
  const told: string[] = []
  return {
    told,
    page: {
      begin: (folder: string) => told.push(`begin ${folder}`),
      checked: (folder: string, checks: readonly { ok: boolean }[]) =>
        told.push(`checked ${folder} ${checks.map((check) => (check.ok ? 'ok' : 'no')).join(',')}`),
      refused: (folder: string, problem: string) => told.push(`refused ${folder}: ${problem}`),
      leaveSettings: () => told.push('leave settings'),
    },
  }
}

describe('looking at a folder', () => {
  test('leaves Settings once its checks have come', async () => {
    const world = firstRunWorld()
    world.checkSets.set('/work/fine', CHECKS.allPass)
    const { told, page } = recorder()
    await lookAtFolder(world.owner, '/work/fine', page)
    expect(told).toEqual(['begin /work/fine', 'checked /work/fine ok,ok,ok', 'leave settings'])
  })

  test('leaves Settings for a folder whose checks fail: the page it shows is the first-run page', async () => {
    const world = firstRunWorld()
    world.checkSets.set('/work/plain', CHECKS.notARepo)
    const { told, page } = recorder()
    await lookAtFolder(world.owner, '/work/plain', page)
    expect(told).toEqual(['begin /work/plain', 'checked /work/plain no,ok,ok', 'leave settings'])
  })

  test('keeps Settings while the checks are still being read', async () => {
    const world = firstRunWorld()
    let answer: () => void = () => {}
    const held = new Promise<void>((resolve) => (answer = resolve))
    world.owner.handle('board.checks', async () => {
      await held
      return { checks: [...CHECKS.allPass] }
    })
    const { told, page } = recorder()
    const looking = lookAtFolder(world.owner, '/work/slow', page)
    expect(told).toEqual(['begin /work/slow'])
    answer()
    await looking
    expect(told).toEqual(['begin /work/slow', 'checked /work/slow ok,ok,ok', 'leave settings'])
  })

  test('leaves Settings when the daemon cannot read the checks, so its words are seen', async () => {
    const world = firstRunWorld()
    world.owner.handle('board.checks', () => {
      throw new OwnerError(-32000, 'the daemon could not read the folder')
    })
    const { told, page } = recorder()
    await lookAtFolder(world.owner, '/work/broken', page)
    expect(told).toEqual([
      'begin /work/broken',
      'refused /work/broken: the daemon could not read the folder',
      'leave settings',
    ])
  })

  test('makes no call and tells the page nothing for a blank folder', async () => {
    const world = firstRunWorld()
    const { told, page } = recorder()
    await lookAtFolder(world.owner, '   ', page)
    expect(told).toEqual([])
    expect(world.callsTo('board.checks')).toEqual([])
  })

  test('looks at the folder as typed, without its blanks', async () => {
    const world = firstRunWorld()
    const { told, page } = recorder()
    await lookAtFolder(world.owner, '  /work/fine  ', page)
    expect(told[0]).toBe('begin /work/fine')
    expect(world.callsTo('board.checks')).toEqual([{ root: '/work/fine' }])
  })
})
