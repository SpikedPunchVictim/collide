// View tests for opt-in imported past Claude sessions (0.13, ts-0447-mw).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { ImportedSessionsView } from '../src/runs/ImportedSessions.tsx'
import { NO_FILTERS } from '../src/runs/breakdown.ts'

describe('ImportedSessionsView', () => {
  test('is off until asked for and shows the folder it reads', () => {
    const html = renderToString(
      <ImportedSessionsView
        state={{
          folder: '/Users/me/.claude/projects/-work-repo',
          folder_exists: true,
          available_files: 3,
          rate_card_date: '2026-11-13',
          enabled: false,
          sessions: [],
        }}
        busy={false}
        picked={null}
        detail={null}
        detailError={null}
        filters={NO_FILTERS}
        onImport={() => {}}
        onAskRemove={() => {}}
        onPick={() => {}}
        onFilters={() => {}}
      />,
    )
    expect(html).toContain('Off until you ask')
    expect(html).toContain('/Users/me/.claude/projects/-work-repo')
    expect(html).toContain('3 transcript files')
    expect(html).toContain('Import past sessions')
    expect(html).not.toContain('Remove all imported')
  })

  test('renders an imported session marked as Imported with estimated rate-card cost and identical figures', () => {
    const session = {
      run: 'import-b1-sess-1',
      session_id: 'sess-1',
      file_name: 'sess-1.jsonl',
      started_ms: 1_763_200_800_000,
      ended_ms: 1_763_200_810_000,
      model: 'claude-sonnet-4-5',
      rate_card_date: '2026-11-13',
      imported_ms: 1_800_000_000_000,
      skipped_lines: 1,
      unknown_records: 2,
      cost_usd: 0.0125,
    }
    const html = renderToString(
      <ImportedSessionsView
        state={{
          folder: '/Users/me/.claude/projects/-work-repo',
          folder_exists: true,
          available_files: 1,
          rate_card_date: '2026-11-13',
          enabled: true,
          sessions: [session],
        }}
        busy={false}
        picked={session}
        detail={{
          run: session.run,
          record: {
            run: session.run,
            state: { state: 'ended', outcome: 'imported' },
            presence: 'present',
            tool_calls: 1,
            decisions: [],
            calls: [
              {
                phase: 'session',
                scope: 'turn',
                quality: 'exact',
                input: 150,
                output: 100,
                cache_read: 19_000,
                cache_write: 2_500,
                cost: { amount: 0.0125, currency: 'USD' },
              },
            ],
            phases: [
              {
                phase: 'session',
                active_ms: 10_000,
                wait_ms: 0,
                never_ran: false,
                context: {
                  start_weight: 17_100,
                  peak_context: 17_100,
                  compactions: [],
                  cold_returns: [],
                  oversized_outputs: [],
                  repeated_failures: [],
                  findings: [],
                },
              },
            ],
            warnings: [],
            imported: {
              session_id: 'sess-1',
              folder: '/Users/me/.claude/projects/-work-repo',
              file_name: 'sess-1.jsonl',
              rate_card_date: '2026-11-13',
              imported_ms: 1_800_000_000_000,
              skipped_lines: 1,
              unknown_records: 2,
            },
          },
          allCalls: {
            calls: [
              {
                call_id: 'call_1',
                phase: 'session',
                tool: 'Bash',
                command: 'cargo test',
                started_ms: 1_763_200_803_000,
                ended_ms: 1_763_200_806_000,
                duration_ms: 3_000,
                counted_ms: 3_000,
                result: 'failed',
              },
            ],
            summed_ms: 3_000,
            wall_ms: 3_000,
            untimed: 0,
            phases: [
              {
                phase: 'session',
                started_ms: 1_763_200_800_000,
                ended_ms: 1_763_200_810_000,
              },
            ],
          },
          shownCalls: {
            calls: [
              {
                call_id: 'call_1',
                phase: 'session',
                tool: 'Bash',
                command: 'cargo test',
                started_ms: 1_763_200_803_000,
                ended_ms: 1_763_200_806_000,
                duration_ms: 3_000,
                counted_ms: 3_000,
                result: 'failed',
              },
            ],
            summed_ms: 3_000,
            wall_ms: 3_000,
            untimed: 0,
            phases: [
              {
                phase: 'session',
                started_ms: 1_763_200_800_000,
                ended_ms: 1_763_200_810_000,
              },
            ],
          },
        }}
        detailError={null}
        filters={NO_FILTERS}
        onImport={() => {}}
        onAskRemove={() => {}}
        onPick={() => {}}
        onFilters={() => {}}
      />,
    )
    expect(html).toContain('Imported')
    expect(html).toContain('sess-1.jsonl')
    expect(html).toContain('Cost (estimated, rate card 2026-11-13)')
    expect(html).toContain('$0.0125')
    expect(html).toContain('1 torn line skipped')
    expect(html).toContain('2 unknown records')
    expect(html).toContain('Remove all imported')
    expect(html).toContain('17,100 tokens (measured)')
    expect(html).toContain('Bash · cargo')
  })
})
