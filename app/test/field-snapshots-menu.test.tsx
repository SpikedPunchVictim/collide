import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import type { SnapshotEntry } from '../src/field/snapshots.ts'
import { ViewPickerBody } from '../src/field/ViewPicker.tsx'

// Snapshots in the view menu (ts-0204-ea; 0.11, A view and a lens are two things; note 51 of the board mock), drawn
// to text. What a click on Open or Delete does is in `browser/fake-lens.spec.ts`.

const noop = () => {}
const agent = { kind: 'agent', agent: 'claude-haiku', model: 'haiku' } as const
const entries: SnapshotEntry[] = [
  { name: 'Related code', saved_at_ms: Date.parse('2026-11-28T10:44:00Z'), source: agent, groups: 2, tasks: 5 },
  {
    name: 'Theirs',
    saved_at_ms: Date.parse('2026-11-27T09:00:00Z'),
    source: { kind: 'external' },
    groups: 1,
    tasks: 1,
  },
]

function menu(over: Partial<Parameters<typeof ViewPickerBody>[0]> = {}) {
  return renderToString(
    <ViewPickerBody boardName="Larder" views={[]} view={null} onChoose={noop} {...over} />,
  )
}

describe('Snapshots in the view menu', () => {
  test('has no section when the board has none', () => {
    expect(menu({ snapshots: [] })).not.toContain('Snapshots')
    expect(menu()).not.toContain('Snapshots')
  })

  test('lists each snapshot by name, with that it is a lens, when it was saved and by whom', () => {
    const html = menu({ snapshots: entries })
    expect(html).toContain('Snapshots, yours')
    expect(html).toContain('Related code')
    expect(html).toMatch(/a lens · saved \d\d:\d\d · by claude-haiku \(haiku\)/)
    expect(html).toContain('by external client')
    expect(html.indexOf('Related code')).toBeLessThan(html.indexOf('Theirs'))
  })

  test('each snapshot can be opened and deleted', () => {
    const html = menu({ snapshots: entries, onOpenSnapshot: noop, onDeleteSnapshot: async () => {} })
    expect(html).toContain('aria-label="Delete the snapshot Related code"')
    expect(html).toContain('aria-label="Delete the snapshot Theirs"')
  })

  test('a name is text, never markup', () => {
    const html = menu({ snapshots: [{ ...entries[0]!, name: '<img src=x onerror=alert(1)>' }] })
    expect(html).not.toContain('<img')
    expect(html).toContain('&lt;img')
  })

  test('says in plain words which files of the folder it could not read, and still lists the others', () => {
    const html = menu({ snapshots: entries, snapshotProblems: ['junk.json: it is not a snapshot'] })
    expect(html).toContain('junk.json: it is not a snapshot')
    expect(html).toContain('Related code')
  })

  test('says why the list could not be read, when it could not', () => {
    const html = menu({ snapshots: [], snapshotWhy: 'the daemon is busy' })
    expect(html).toContain('Snapshots could not be read.')
    expect(html).toContain('the daemon is busy')
  })
})
