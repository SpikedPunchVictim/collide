// Unit tests for PR-style inline diff comments compiled into structured re-prompts (ts-0326-ak).
import { renderToString } from 'react-dom/server'
import { describe, expect, test, vi } from 'vitest'
import {
  addDiffComment,
  clearDraftComments,
  deleteDiffComment,
  editDiffComment,
  formatStructuredReprompt,
  readDraftComments,
  writeDraftComments,
} from '../src/loop/diff-comments.ts'
import { Queue } from '../src/loop/Queue.tsx'
import type { QueueItem } from '../src/loop/types.ts'

describe('diff-comments model and structured re-prompt formatting', () => {
  test('anchors, edits, deletes, and compiles multi-file comments plus general note', () => {
    let list = addDiffComment([], {
      path: 'host/src/daemon.rs',
      line: 42,
      lineIndex: 5,
      lineKind: 'add',
      snippet: 'let x = foo().unwrap();',
      body: 'Handle this error instead of unwrap()',
    })
    list = addDiffComment(list, {
      path: 'app/src/App.tsx',
      line: 108,
      lineIndex: 12,
      lineKind: 'add',
      snippet: '<Button onClick={run}>Go</Button>',
      body: 'Disable button while submitting',
    })
    expect(list).toHaveLength(2)

    const edited = editDiffComment(list, list[0]!.id, 'Propagate error via ? instead of unwrap()')
    expect(edited[0]!.body).toBe('Propagate error via ? instead of unwrap()')

    const formatted = formatStructuredReprompt(edited, 'Re-run unit tests after fixing.')
    expect(formatted).toContain('## Review Comments')
    expect(formatted).toContain('### `host/src/daemon.rs`')
    expect(formatted).toContain('**Line 42** (`let x = foo().unwrap();`): Propagate error via ? instead of unwrap()')
    expect(formatted).toContain('### `app/src/App.tsx`')
    expect(formatted).toContain('**Line 108**')
    expect(formatted).toContain('## Additional Notes\nRe-run unit tests after fixing.')

    const removed = deleteDiffComment(edited, edited[0]!.id)
    expect(removed).toHaveLength(1)
    expect(removed[0]!.path).toBe('app/src/App.tsx')
  })

  test('returns plain trimmed note unchanged when there are no inline comments', () => {
    expect(formatStructuredReprompt([], '  Fix formatting  ')).toBe('Fix formatting')
  })

  test('preserves draft comments across tab switches and clears them on submit/discard', () => {
    const itemId = 'run-99-review'
    clearDraftComments(itemId)
    const saved = addDiffComment([], {
      path: 'src/a.ts',
      line: 10,
      lineIndex: 2,
      lineKind: 'add',
      snippet: 'const a = 1',
      body: 'Rename to count',
    })
    writeDraftComments(itemId, saved)
    expect(readDraftComments(itemId)).toHaveLength(1)

    // Queue ReviewItem picks up preserved drafts on mount (simulating returning from another tab).
    const item: QueueItem = {
      id: itemId,
      kind: 'review',
      run: 'run-99',
      task: 'plan:ts-0326-ak',
      since_ms: 1_000,
      title: 'The agent finished and its changes are ready to review',
      untrusted_input: false,
      show: [],
      answers: ['accept', 'reprompt', 'discard'],
    }
    const noopActions = {
      allowOnce: vi.fn(async () => {}),
      deny: vi.fn(async () => {}),
      allowHostForRun: vi.fn(async () => {}),
      allowHostForPhase: vi.fn(async () => {}),
      denyHost: vi.fn(async () => {}),
      revokeHost: vi.fn(async () => {}),
      rewind: vi.fn(async () => {}),
      accept: vi.fn(async () => {}),
      acceptLeavingPrivate: vi.fn(async () => {}),
      keepAndAccept: vi.fn(async () => {}),
      cancelAccept: vi.fn(),
      keepFollowUp: vi.fn(async () => {}),
      dismiss: vi.fn(async () => {}),
      retry: vi.fn(async () => {}),
      reprompt: vi.fn(async () => {}),
      discard: vi.fn(async () => {}),
      keep: vi.fn(),
      pickFile: vi.fn(async () => {}),
      openItem: vi.fn(async () => {}),
      dismissRefusal: vi.fn(),
    }
    const html = renderToString(
      <Queue
        open={item}
        others={[]}
        diff={{
          base: 'aaa',
          head: 'bbb',
          files: [{ path: 'src/a.ts', status: 'modified', additions: 1, deletions: 0 }],
          collapsed: [],
          more: 0,
        }}
        diffProblem={null}
        followUps={[]}
        followUpsProblem={null}
        askingAccept={false}
        picked="src/a.ts"
        patch={{ text: '@@ -1,1 +1,2 @@\n+const a = 1\n', truncated: false }}
        sending={false}
        hostRefusal={null}
        sourceFacts={{}}
        confirmingDiscard={false}
        budget={{ usd: 5 }}
        record={null}
        actions={noopActions}
      />,
    )
    expect(html).toContain('Inline comments (1)')
    expect(html).toContain('src/a.ts:10')
    expect(html).toContain('Rename to count')
    expect(html).toContain('Send back (1 comments)')
    expect(html).toContain('+ Comment')

    clearDraftComments(itemId)
    expect(readDraftComments(itemId)).toHaveLength(0)
  })
})
