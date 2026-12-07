import { describe, expect, test } from 'vitest'
import { OPTION_MAX, readItem } from '../src/item.ts'

const valid = { id: 'ts-0001-aa', kind: 'task', status: 'ready', title: 'Made-up item' }
const reason = (changes: Record<string, unknown>): string | undefined => {
  const result = readItem({ ...valid, ...changes })
  return result.ok ? undefined : result.reason
}

test('the smallest valid frontmatter has defaults for owners, links and fields', () => {
  expect(readItem(valid)).toEqual({ ok: true, item: { ...valid, alias: null, owners: [], links: [], fields: {} } })
})

test.each([
  ['a number id', { id: 1234 }, 'id must be a string'],
  ['a null id', { id: null }, 'id must be a string, not null'],
  ['a boolean title', { title: true }, 'title must be a non-empty string'],
  ['a blank title', { title: '  ' }, 'title must be a non-empty string'],
  ['a number alias', { alias: 5 }, 'alias must be a string'],
  ['a list kind', { kind: ['task'] }, 'kind must be a non-empty string, not a list'],
  ['a number status', { status: 1 }, 'status must be one of'],
  ['owners that is not a list', { owners: 'me' }, 'owners must be a list of strings'],
  ['an owner that is a number', { owners: [1] }, 'owners must be a list of strings'],
  ['links that is not a list', { links: 'none' }, 'links must be a list'],
  ['a link with an extra key', { links: [{ type: 'blocked-by', to: 'ts-0002-aa', blocking: true }] }, 'only type and to'],
  ['a link target that is a number', { links: [{ type: 'blocked-by', to: 1e10 }] }, 'links[0].to must be a string'],
  ['a mapping field', { extra: { a: 1 } }, 'field "extra" must be a string'],
  ['a number field', { extra: 12 }, 'field "extra" must be a string'],
  ['a null field', { extra: null }, 'field "extra" must be a string, a boolean or a list of strings, not null'],
  ['a list of numbers field', { extra: [1, 2] }, 'field "extra"'],
])('%s is refused', (_name, changes, expected) => {
  expect(reason(changes)).toContain(expected)
})

test('a field that is a string, a boolean or a list of strings is kept as it is', () => {
  const result = readItem({ ...valid, hash: '3e10', done: true, tags: ['a', 'b'] })
  expect(result).toMatchObject({ ok: true, item: { fields: { hash: '3e10', done: true, tags: ['a', 'b'] } } })
})

test('a key named __proto__ is refused, so it can never reach the fields object', () => {
  const frontmatter = JSON.parse('{"id":"ts-0001-aa","kind":"task","status":"ready","title":"t","__proto__":"x"}')
  expect(readItem(frontmatter)).toEqual({ ok: false, reason: 'the key "__proto__" is reserved' })
})

describe('a question\'s options and recommended', () => {
  const asked = { id: 'qu-0001-aa', kind: 'question', status: 'open', title: 'Which store?' }
  const problem = (extra: Record<string, unknown>): string | undefined => {
    const result = readItem({ ...asked, ...extra })
    return result.ok ? undefined : result.reason
  }

  test('options and one recommended of them are kept as fields', () => {
    const result = readItem({ ...asked, options: ['File store', 'Database'], recommended: 'Database' })
    expect(result).toMatchObject({
      ok: true,
      item: { fields: { options: ['File store', 'Database'], recommended: 'Database' } },
    })
  })

  test('options with no recommended is valid', () => {
    expect(readItem({ ...asked, options: ['A', 'B', 'C'] }).ok).toBe(true)
  })

  test('a recommended that is not one of the options names both fields', () => {
    const reason = problem({ options: ['A', 'B'], recommended: 'C' })
    expect(reason).toContain('"recommended"')
    expect(reason).toContain('"options"')
    expect(reason).toContain('"C"')
  })

  test('a recommended that differs from an option only in case is not one of them', () => {
    expect(problem({ options: ['A', 'B'], recommended: 'a' })).toContain('"recommended"')
  })

  test('a recommended with no options is a problem', () => {
    expect(problem({ recommended: 'A' })).toContain('"recommended" needs "options"')
  })

  test('two options equal ignoring case are a problem that names them', () => {
    expect(problem({ options: ['Yes', 'No', 'yes'] })).toContain('"Yes" and "yes"')
  })

  test.each([
    ['one option', { options: ['A'] }, 'at least 2'],
    ['no options', { options: [] }, 'at least 2'],
    ['an options that is a string', { options: 'A, B' }, 'a list'],
    ['an options that is a boolean', { options: true }, 'a list'],
    ['an empty label', { options: ['A', ''] }, 'options[1]'],
    ['a label with 81 characters', { options: ['A', 'x'.repeat(OPTION_MAX + 1)] }, 'options[1]'],
    ['a label with a space at the end', { options: ['A', 'B '] }, 'options[1]'],
    ['a label with a line break', { options: ['A', 'B\nC'] }, 'options[1]'],
    ['a recommended that is a list', { options: ['A', 'B'], recommended: ['A'] }, '"recommended" must be'],
  ])('%s is a problem', (_name, extra, said) => {
    expect(problem(extra)).toContain(said)
  })

  test('a label with 80 characters is valid', () => {
    expect(readItem({ ...asked, options: ['A', 'x'.repeat(OPTION_MAX)] }).ok).toBe(true)
  })

  test('a task with options is read as it is: the fields of another kind are not checked', () => {
    expect(readItem({ ...valid, options: ['A'], recommended: 'Z' }).ok).toBe(true)
  })
})
