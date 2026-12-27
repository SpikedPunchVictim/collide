// Unit tests for LaunchDialog guard modes (ts-0567-gc).
import { describe, expect, test } from 'vitest'
import { DEFAULT_GUARD_MODE, GUARD_MODES, guardModeWords, guardSourceWords } from '../src/loop/guard.ts'
import { renderToString } from 'react-dom/server'
import { LaunchDialog } from '../src/runs/LaunchDialog.tsx'
import type { OwnerClient } from '../src/owner/client.ts'

const fakeOwner = {
  rpc: async () => {
    throw new Error('not called in SSR')
  },
} as unknown as OwnerClient

describe('LaunchDialog guard modes', () => {
  test('offers only the daemon guard modes from GUARD_MODES, marking the usual choice', () => {
    const html = renderToString(
      <LaunchDialog
        owner={fakeOwner}
        boardId="board-1"
        task={{ key: 'scratch:1', title: 'Fix bug', status: 'ready' }}
        defaultBudget="5"
        defaultGuardMode="contained"
        defaultPresence="present"
        onLaunch={async () => ({ started: null, problems: [] })}
        onClosed={() => {}}
      />,
    )
    for (const each of GUARD_MODES) {
      expect(html).toContain(`value="${each.mode}"`)
      expect(html).toContain(each.label)
    }
    expect(html).toContain('(usual)')
    expect(html).not.toContain('value="guarded"')
    expect(html).not.toContain('value="open"')
    expect(html).toContain(guardModeWords(DEFAULT_GUARD_MODE))
  })

  test('shows Ask everything when defaultGuardMode is ask_everything', () => {
    const html = renderToString(
      <LaunchDialog
        owner={fakeOwner}
        boardId="board-1"
        task={{ key: 'scratch:1', title: 'Fix bug', status: 'ready' }}
        defaultBudget="5"
        defaultGuardMode="ask_everything"
        defaultPresence="present"
        onLaunch={async () => ({ started: null, problems: [] })}
        onClosed={() => {}}
      />,
    )
    expect(html).toContain(guardModeWords('ask_everything'))
    expect(html).toContain('selected=""')
    expect(guardSourceWords('untrusted_author', 'Untrusted author.')).toBe('Untrusted author.')
  })
})
