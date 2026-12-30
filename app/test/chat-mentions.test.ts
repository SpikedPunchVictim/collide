// When the chat's `@` mention list opens, how it narrows, and how picked names resolve to ids or paths (ts-0549-mn).
import { describe, expect, test } from 'vitest'
import {
  adjustMentionSpans,
  applyMention,
  filterMentions,
  findMentionQuery,
  type MentionItem,
  resolveMentions,
} from '../src/chat/mentions.ts'

const catalog: readonly MentionItem[] = [
  { kind: 'task', ref: 'ts-0545-ch', name: 'Build one chat', detail: 'ts-0545-ch' },
  { kind: 'task', ref: 'ts-0549-mn', name: 'Mention with @', detail: 'ts-0549-mn' },
  { kind: 'run', ref: 'run-42', name: 'Chat polish run', detail: 'run-42' },
  { kind: 'run', ref: 'run-99', name: 'Fix paste folding', detail: 'run-99' },
  { kind: 'file', ref: 'app/src/chat/Chat.tsx', name: 'Chat.tsx', detail: 'app/src/chat/Chat.tsx' },
  { kind: 'file', ref: 'app/src/chat/paste.ts', name: 'paste.ts', detail: 'app/src/chat/paste.ts' },
  { kind: 'file', ref: 'core/src/owner.rs', name: 'owner.rs', detail: 'core/src/owner.rs' },
]

describe('findMentionQuery', () => {
  test('opens at the start of the box and after whitespace or opening punctuation', () => {
    expect(findMentionQuery('@', 1)).toEqual({ start: 0, end: 1, query: '' })
    expect(findMentionQuery('@ch', 3)).toEqual({ start: 0, end: 3, query: 'ch' })
    expect(findMentionQuery('See @ts-054', 11)).toEqual({ start: 4, end: 11, query: 'ts-054' })
    expect(findMentionQuery('first\n@chat', 11)).toEqual({ start: 6, end: 11, query: 'chat' })
    expect(findMentionQuery('(@src/chat', 10)).toEqual({ start: 1, end: 10, query: 'src/chat' })
    expect(findMentionQuery('[@file', 6)).toEqual({ start: 1, end: 6, query: 'file' })
    expect(findMentionQuery('"@file', 6)).toEqual({ start: 1, end: 6, query: 'file' })
  })

  test('stays closed for @ inside a word, email address, URL, path, or double @@', () => {
    expect(findMentionQuery('alice@example.com', 17)).toBeNull()
    expect(findMentionQuery('alice@', 6)).toBeNull()
    expect(findMentionQuery('first.last@domain.org', 14)).toBeNull()
    expect(findMentionQuery('user_1@host', 10)).toBeNull()
    expect(findMentionQuery('foo-bar@baz', 11)).toBeNull()
    expect(findMentionQuery('http://user@host', 16)).toBeNull()
    expect(findMentionQuery('node_modules/@types', 19)).toBeNull()
    expect(findMentionQuery('@@', 2)).toBeNull()
  })

  test('closes after whitespace and ignores caret at 0 or past the end', () => {
    expect(findMentionQuery('@chat next', 10)).toBeNull()
    expect(findMentionQuery('hello', 0)).toBeNull()
    expect(findMentionQuery('@chat', 0)).toBeNull()
    expect(findMentionQuery('@chat', 99)).toBeNull()
  })

  test('does not re-open inside an already picked mention span', () => {
    const spans = [{ start: 4, end: 19, item: catalog[0]! }]
    expect(findMentionQuery('See @Build one chat ', 19, spans)).toBeNull()
    expect(findMentionQuery('See @Build one chat ', 10, spans)).toBeNull()
    expect(findMentionQuery('See @Build one chat @', 21, spans)).toEqual({ start: 20, end: 21, query: '' })
  })

  test('reads the query ending at the caret when editing in the middle of text', () => {
    expect(findMentionQuery('Look at @pa later', 11)).toEqual({ start: 8, end: 11, query: 'pa' })
  })
})

describe('filterMentions', () => {
  test('orders empty queries by kind (tasks, runs, files) and honours limit', () => {
    expect(filterMentions(catalog, '').map((item) => item.kind)).toEqual([
      'task',
      'task',
      'run',
      'run',
      'file',
      'file',
      'file',
    ])
    expect(filterMentions(catalog, '', 3).map((item) => item.ref)).toEqual([
      'ts-0545-ch',
      'ts-0549-mn',
      'run-42',
    ])
  })

  test('narrows case-insensitively by name, ref, and detail', () => {
    expect(filterMentions(catalog, 'TS-0545').map((item) => item.ref)).toEqual(['ts-0545-ch'])
    expect(filterMentions(catalog, 'owner').map((item) => item.ref)).toEqual(['core/src/owner.rs'])
    expect(filterMentions(catalog, 'src/chat').map((item) => item.ref)).toEqual([
      'app/src/chat/Chat.tsx',
      'app/src/chat/paste.ts',
    ])
    expect(filterMentions(catalog, 'polish').map((item) => item.ref)).toEqual(['run-42'])
    expect(filterMentions(catalog, 'does-not-exist')).toEqual([])
  })

  test('ranks exact and prefix matches before word and substring matches', () => {
    const items: MentionItem[] = [
      { kind: 'file', ref: 'app/src/rechat.ts', name: 'rechat.ts' },
      { kind: 'file', ref: 'app/src/chat-box.ts', name: 'chat-box.ts' },
      { kind: 'file', ref: 'app/src/my-chat.ts', name: 'my-chat.ts' },
      { kind: 'file', ref: 'app/src/chat', name: 'chat' },
    ]
    expect(filterMentions(items, 'chat').map((item) => item.name)).toEqual([
      'chat',
      'chat-box.ts',
      'my-chat.ts',
      'rechat.ts',
    ])
  })
})

describe('applyMention, adjustMentionSpans, and resolveMentions', () => {
  test('inserts the display name with a trailing space and resolves to the id or path on send', () => {
    const query = findMentionQuery('Look at @bu', 11)!
    const first = applyMention('Look at @bu', query, catalog[0]!, [])
    expect(first.draft).toBe('Look at @Build one chat ')
    expect(first.caret).toBe(first.draft.length)

    const withSecondTrigger = `${first.draft}and @ch`
    const query2 = findMentionQuery(withSecondTrigger, withSecondTrigger.length, first.spans)!
    const second = applyMention(withSecondTrigger, query2, catalog[4]!, first.spans)
    expect(second.draft).toBe('Look at @Build one chat and @Chat.tsx ')

    const resolved = resolveMentions(second.draft, second.spans)
    expect(resolved.text).toBe('Look at ts-0545-ch and app/src/chat/Chat.tsx')
    expect(resolved.mentions.map((item) => item.ref)).toEqual(['ts-0545-ch', 'app/src/chat/Chat.tsx'])
    expect(resolved.segments).toEqual([
      { kind: 'text', text: 'Look at ' },
      { kind: 'mention', mention: catalog[0] },
      { kind: 'text', text: ' and ' },
      { kind: 'mention', mention: catalog[4] },
    ])
  })

  test('keeps spans aligned when editing before or after, and drops a span edited inside', () => {
    const applied = applyMention('@pa', findMentionQuery('@pa', 3)!, catalog[5]!, [])
    expect(applied.draft).toBe('@paste.ts ')

    const prepended = adjustMentionSpans(applied.draft, `Check ${applied.draft}`, applied.spans)
    expect(resolveMentions(`Check ${applied.draft}`, prepended).text).toBe('Check app/src/chat/paste.ts')

    const trimmedSpace = adjustMentionSpans(applied.draft, '@paste.ts', applied.spans)
    expect(resolveMentions('@paste.ts', trimmedSpace).text).toBe('app/src/chat/paste.ts')

    const broken = adjustMentionSpans(applied.draft, '@paste.t ', applied.spans)
    expect(broken).toEqual([])
    expect(resolveMentions('@paste.t ', broken)).toEqual({
      text: '@paste.t',
      segments: undefined,
      mentions: [],
    })
  })

  test('preserves spans when @-prefixed text is inserted immediately before them and drops internal edits', () => {
    const startMention = applyMention('@bu', findMentionQuery('@bu', 3)!, catalog[0]!, [])
    expect(startMention.draft).toBe('@Build one chat ')

    const atStart = '@@Build one chat '
    const afterAtStart = adjustMentionSpans(startMention.draft, atStart, startMention.spans)
    expect(afterAtStart).toEqual([{ start: 1, end: 16, item: catalog[0]! }])
    expect(resolveMentions(atStart, afterAtStart).text).toBe('@ts-0545-ch')

    const mid = applyMention('Check @bu', findMentionQuery('Check @bu', 9)!, catalog[0]!, [])
    expect(mid.draft).toBe('Check @Build one chat ')
    const midAt = 'Check @@Build one chat '
    const afterMidAt = adjustMentionSpans(mid.draft, midAt, mid.spans)
    expect(afterMidAt).toEqual([{ start: 7, end: 22, item: catalog[0]! }])
    expect(resolveMentions(midAt, afterMidAt).text).toBe('Check @ts-0545-ch')

    const unfolded = '@import "tailwindcss";\n\n@Build one chat '
    const afterUnfold = adjustMentionSpans(startMention.draft, unfolded, startMention.spans)
    expect(afterUnfold).toEqual([{ start: 24, end: 39, item: catalog[0]! }])
    expect(resolveMentions(unfolded, afterUnfold).text).toBe('@import "tailwindcss";\n\nts-0545-ch')

    expect(adjustMentionSpans(startMention.draft, '@BBuild one chat ', startMention.spans)).toEqual([])
    expect(adjustMentionSpans(startMention.draft, '@uild one chat ', startMention.spans)).toEqual([])
    expect(adjustMentionSpans(startMention.draft, '@Xuild one chat ', startMention.spans)).toEqual([])
    expect(adjustMentionSpans(startMention.draft, '@Build one  chat ', startMention.spans)).toEqual([])
  })

  test('distinguishes duplicate display names by span position', () => {
    const firstFile: MentionItem = { kind: 'file', ref: 'app/index.ts', name: 'index.ts' }
    const secondFile: MentionItem = { kind: 'file', ref: 'host/index.ts', name: 'index.ts' }
    const one = applyMention('@in', findMentionQuery('@in', 3)!, firstFile, [])
    const raw2 = `${one.draft}vs @in`
    const two = applyMention(raw2, findMentionQuery(raw2, raw2.length, one.spans)!, secondFile, one.spans)
    expect(resolveMentions(two.draft, two.spans).text).toBe('app/index.ts vs host/index.ts')
  })

  test('does not add a second space when whitespace already follows the caret', () => {
    const query = findMentionQuery('See @ch here', 7)!
    const applied = applyMention('See @ch here', query, catalog[4]!, [])
    expect(applied.draft).toBe('See @Chat.tsx here')
    expect(applied.caret).toBe(13)
  })
})
