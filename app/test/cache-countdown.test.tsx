// Unit tests for Queue prompt-cache countdown badge and cold-resume handoff toggle (ts-0324-rn).
import { renderToString } from 'react-dom/server'
import { describe, expect, test, vi } from 'vitest'
import {
  CacheBadge,
  ColdResumeToggle,
  describeCacheWindow,
  formatColdReprompt,
} from '../src/loop/CacheCountdown.tsx'
import { Queue } from '../src/loop/Queue.tsx'
import type { QueueItem } from '../src/loop/types.ts'

describe('CacheCountdown', () => {
  test('classifies warm, expiring (<10m), and cold cache windows accurately', () => {
    expect(describeCacheWindow(undefined)).toBeNull()
    expect(describeCacheWindow({ warm_secs_left: 2520 })).toEqual({
      freshness: 'warm',
      label: 'Cache warm · 42m left',
    })
    expect(describeCacheWindow({ warm_secs_left: 420 })).toEqual({
      freshness: 'expiring',
      label: 'Cache expiring · 7m left',
    })
    expect(describeCacheWindow({ warm_secs_left: 0 })).toEqual({
      freshness: 'cold',
      label: 'Cache cold · fresh handoff recommended',
    })
  })

  test('renders warning badge below 10m and cold toggle defaulting to fresh handoff', () => {
    const expiringHtml = renderToString(<CacheBadge cache={{ warm_secs_left: 300 }} />)
    expect(expiringHtml).toContain('data-cache-freshness="expiring"')
    expect(expiringHtml).toContain('Cache expiring · 5m left')

    const toggleHtml = renderToString(<ColdResumeToggle mode="fresh_handoff" onChange={() => {}} />)
    expect(toggleHtml).toContain('Prompt cache expired')
    expect(toggleHtml).toContain('Fresh session with deterministic handoff')
    expect(toggleHtml).toContain('Resume full prior transcript')
  })

  test('formats cold re-prompts with fresh-session handoff prefix only when cold and fresh mode selected', () => {
    expect(formatColdReprompt('Fix the lint error', 'fresh_handoff', true)).toBe(
      '[fresh-session handoff]\nFix the lint error',
    )
    expect(formatColdReprompt('Fix the lint error', 'resume_transcript', true)).toBe('Fix the lint error')
    expect(formatColdReprompt('Fix the lint error', 'fresh_handoff', false)).toBe('Fix the lint error')
  })

  test('Queue ReviewItem renders cache badge and cold-resume strategy toggle when cache is cold', () => {
    const item: QueueItem = {
      id: 'run-1-review',
      kind: 'review',
      run: 'run-1',
      task: 'plan:ts-0324-rn',
      since_ms: 1_000,
      title: 'The agent finished and its changes are ready to review',
      untrusted_input: false,
      cache: { warm_secs_left: 0 },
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
        diff={{ base: 'aaa', head: 'bbb', files: [], collapsed: [], more: 0 }}
        diffProblem={null}
        followUps={[]}
        followUpsProblem={null}
        askingAccept={false}
        picked={null}
        patch={null}
        sending={false}
        hostRefusal={null}
        sourceFacts={{}}
        confirmingDiscard={false}
        budget={{ usd: 5 }}
        record={null}
        actions={noopActions}
      />,
    )
    expect(html).toContain('Cache cold · fresh handoff recommended')
    expect(html).toContain('Cold resume strategy')
  })
})
