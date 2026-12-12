import { describe, expect, test } from 'vitest'
import {
  MAX_PATH,
  NO_TRAIL,
  type Target,
  type Trail,
  back,
  clear,
  crumb,
  crumbsOf,
  open,
  unfold,
} from '../src/drawer/trail.ts'

// The path back through the drawer (ts-0284-xk; note 99), as a model with no React in it.

const task = (id: string): Target => ({ kind: 'task', id })
const epic = (id: string): Target => ({ kind: 'epic', id })
const ids = (trail: Trail) => trail.path.map((each) => each.id)

/** A path of earlier targets a, b, c... with `unfolded` as given. */
const pathOf = (names: string, unfolded = false): Trail => ({ path: [...names].map(task), unfolded })

describe('opening from the drawer', () => {
  test('adds the target it replaced to the path', () => {
    expect(ids(open(NO_TRAIL, task('a'), task('b')))).toEqual(['a'])
    expect(ids(open(pathOf('a'), task('b'), task('c')))).toEqual(['a', 'b'])
  })

  test('adds an epic as it adds a task, and keeps a task and an epic of one id apart', () => {
    const trail = open(NO_TRAIL, epic('x'), task('x'))
    expect(trail.path).toEqual([epic('x')])
    expect(open(trail, task('x'), epic('x')).path).toEqual([])
  })

  test('the target already shown changes nothing', () => {
    const trail = pathOf('ab')
    expect(open(trail, task('c'), task('c'))).toBe(trail)
  })

  test('one already on the path goes back to it, and drops it and those after it', () => {
    expect(ids(open(pathOf('abc'), task('d'), task('b')))).toEqual(['a'])
    expect(ids(open(pathOf('abc'), task('d'), task('a')))).toEqual([])
  })

  test('with nothing shown it starts no path', () => {
    expect(ids(open(pathOf('ab'), null, task('c')))).toEqual([])
  })

  test('holds no more than the bound, and drops the oldest', () => {
    let trail: Trail = NO_TRAIL
    for (let step = 0; step < MAX_PATH + 5; step += 1) trail = open(trail, task(`t${step}`), task(`t${step + 1}`))
    expect(trail.path).toHaveLength(MAX_PATH)
    expect(trail.path[0]).toEqual(task('t5'))
    expect(trail.path[MAX_PATH - 1]).toEqual(task(`t${MAX_PATH + 4}`))
  })
})

describe('going back', () => {
  test('a crumb shows that target and drops it and those after it', () => {
    const step = crumb(pathOf('abc'), 1)!
    expect(step.target).toEqual(task('b'))
    expect(ids(step.trail)).toEqual(['a'])
  })

  test('a crumb that is not on the path does nothing', () => {
    expect(crumb(pathOf('ab'), 2)).toBeNull()
    expect(crumb(pathOf('ab'), -1)).toBeNull()
  })

  test('back is the last crumb', () => {
    const step = back(pathOf('abc'))!
    expect(step.target).toEqual(task('c'))
    expect(ids(step.trail)).toEqual(['a', 'b'])
  })

  test('back from one drawer alone goes nowhere', () => {
    expect(back(NO_TRAIL)).toBeNull()
  })

  test('back skips a target that left the board, and drops it', () => {
    const step = back(pathOf('abc'), (target) => target.id !== 'c')!
    expect(step.target).toEqual(task('b'))
    expect(ids(step.trail)).toEqual(['a'])
  })

  test('back with none left on the board goes nowhere', () => {
    expect(back(pathOf('ab'), () => false)).toBeNull()
  })
})

describe('ending the path', () => {
  test('clearing leaves no path', () => {
    expect(ids(clear(pathOf('abc', true)))).toEqual([])
    expect(clear(pathOf('abc', true)).unfolded).toBe(false)
  })
})

describe('the crumbs drawn', () => {
  test('one drawer alone has none', () => {
    expect(crumbsOf(NO_TRAIL)).toEqual([])
  })

  test('up to three earlier ones are all shown', () => {
    expect(crumbsOf(pathOf('abc'))).toEqual([
      { type: 'crumb', index: 0 },
      { type: 'crumb', index: 1 },
      { type: 'crumb', index: 2 },
    ])
  })

  test('past three, the first, a fold of the middle ones, and the last two', () => {
    expect(crumbsOf(pathOf('abcd'))).toEqual([
      { type: 'crumb', index: 0 },
      { type: 'fold', from: 1, to: 2 },
      { type: 'crumb', index: 2 },
      { type: 'crumb', index: 3 },
    ])
    expect(crumbsOf(pathOf('abcdefg')).filter((each) => each.type === 'fold')).toEqual([
      { type: 'fold', from: 1, to: 5 },
    ])
  })

  test('the fold unfolds the whole path, and any step folds it again', () => {
    const open4 = unfold(pathOf('abcd'))
    expect(crumbsOf(open4)).toHaveLength(4)
    expect(crumbsOf(open4).every((each) => each.type === 'crumb')).toBe(true)
    expect(open(open4, task('e'), task('f')).unfolded).toBe(false)
    expect(crumb(open4, 1)!.trail.unfolded).toBe(false)
    expect(back(open4)!.trail.unfolded).toBe(false)
  })
})
