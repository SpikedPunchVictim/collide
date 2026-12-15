// Unit tests for Settings toolchain cache usage, refresh, and clear controls (ts-0334-qs).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { CachePanel, formatBytes } from '../src/settings/CachePanel.tsx'

describe('CachePanel', () => {
  test('formats byte sizes cleanly', () => {
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(1536)).toBe('1.5 KB')
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe('2.5 GB')
  })

  test('renders breakdown and disables Refresh/Clear while a board run is active', () => {
    const stats = {
      board: 'b-1',
      totalBytes: 3 * 1024 * 1024 * 1024,
      entries: [
        { folder: 'cargo', bytes: 2 * 1024 * 1024 * 1024 },
        { folder: 'pnpm-store', bytes: 1024 * 1024 * 1024 },
      ],
    }

    const activeHtml = renderToString(
      <CachePanel stats={stats} hasActiveRun onRefresh={async () => null} onClear={async () => null} />,
    )
    expect(activeHtml).toContain('3.0 GB')
    expect(activeHtml).toContain('cargo')
    expect(activeHtml).toContain('pnpm-store')
    expect(activeHtml).toContain('Refresh and Clear are paused while a run on this board is active.')
    expect(activeHtml).toContain('disabled=""')

    const idleHtml = renderToString(
      <CachePanel stats={stats} hasActiveRun={false} onRefresh={async () => null} onClear={async () => null} />,
    )
    expect(idleHtml).toContain('Refresh from host caches')
    expect(idleHtml).toContain('Clear cache')
    expect(idleHtml).not.toContain('disabled=""')
  })
})
