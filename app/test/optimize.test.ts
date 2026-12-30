import { describe, expect, test } from 'vitest'
import { addSavedSession, readSavedSessions } from '../src/comms/kept.ts'
import {
  buildOptimizeCommsSession,
  buildOptimizeTaskInput,
  checkOptimizeAnswer,
  initialOptimizeForm,
  optimizeCapWords,
  optimizeOptionId,
  resolveScheduleEpic,
  safeSourceUrl,
  sanitizeSectionText,
  sanitizeTitle,
} from '../src/runs/optimize.ts'
import { memoryStore } from '../src/tasks/folds.ts'

describe('optimize helpers', () => {
  test('initial form always resets both lift checkboxes off and web search on', () => {
    expect(initialOptimizeForm()).toEqual({
      noSpendCap: false,
      noTimeLimit: false,
      webSearch: true,
    })
  })

  test('checkOptimizeAnswer accepts valid options and rejects bad shapes', () => {
    const valid = checkOptimizeAnswer({
      summary: 'Two ideas found.',
      options: [
        {
          id: 'opt-1',
          title: 'Targeted tests',
          how: 'Pass --test <name> during Build.',
          effort: 'Small',
          saving: 'about 4 min',
          risk: 'Missed test fails later in Review.',
          sources: ['https://doc.rust-lang.org/cargo/commands/cargo-test.html'],
        },
      ],
    })
    expect(valid.ok).toBe(true)

    expect(checkOptimizeAnswer('plain prose').ok).toBe(false)
    expect(checkOptimizeAnswer({ options: [] }).ok).toBe(false)
    expect(checkOptimizeAnswer({ options: [], extra: true }).ok).toBe(false)
    expect(
      checkOptimizeAnswer({
        options: [{ title: 'A', how: 'B', effort: 'S', saving: '1s', risk: 'low' }],
      }).ok,
    ).toBe(false)
    expect(
      checkOptimizeAnswer({
        options: [{ title: 'A', how: 'B', effort: ' ', saving: '1s', risk: 'low', sources: [] }],
      }).ok,
    ).toBe(false)
    expect(
      checkOptimizeAnswer({
        options: [{ title: 'A', how: 'B', effort: 'S', saving: '1s', risk: 'low', sources: [''] }],
      }).ok,
    ).toBe(false)
  })

  test('safeSourceUrl only allows http/https links and blocks javascript:', () => {
    expect(safeSourceUrl('https://nexte.st/')).toBe('https://nexte.st/')
    expect(safeSourceUrl('javascript:alert(1)')).toBeNull()
    expect(safeSourceUrl('host/src/daemon.rs')).toBeNull()
  })

  test('optimizeCapWords notes when the repo budget still applies', () => {
    expect(optimizeCapWords(true, 0.25)).toContain('$0.25')
    expect(optimizeCapWords(true, 0.25)).toContain('still applies')
    expect(optimizeCapWords(true, null)).toBe('No spend cap')
  })

  test('optimizeOptionId preserves explicit id or falls back to opt-N', () => {
    expect(
      optimizeOptionId(
        { id: 'custom', title: 'A', how: 'B', effort: 'S', saving: '1s', risk: 'low', sources: [] },
        0,
      ),
    ).toBe('custom')
    expect(
      optimizeOptionId({ title: 'A', how: 'B', effort: 'S', saving: '1s', risk: 'low', sources: [] }, 1),
    ).toBe('opt-2')
  })

  test('resolveScheduleEpic prefers the run task epic and falls back to board epic', () => {
    const tasks = [
      { key: 'plan:ep-001-aa', id: 'ep-001-aa', kind: 'epic', collections: [] },
      { key: 'plan:ts-0002-bb', id: 'ts-0002-bb', kind: 'task', collections: ['plan:ep-009-zz'] },
    ]
    expect(resolveScheduleEpic(tasks, ['plan:ts-0002-bb'])).toBe('ep-009-zz')
    expect(resolveScheduleEpic(tasks, ['scratch:1'])).toBe('ep-001-aa')
    expect(resolveScheduleEpic([{ key: 'scratch:1', id: '1', kind: 'task', collections: [] }], ['scratch:1'])).toBeNull()
  })

  test('sanitizeTitle and sanitizeSectionText meet collide/plan section rules', () => {
    expect(sanitizeTitle('  Line 1\nLine 2\u0007  ')).toBe('Line 1 Line 2')
    const safe = sanitizeSectionText('# Heading\n## Sub\n```sh\ncargo test\n## inside')
    expect(safe).not.toMatch(/^##?(\s|$)/m)
    expect(safe).toContain('### Heading')
    expect(safe).toContain('### Sub')
    expect(safe).toContain('### inside')
    // Unclosed code fence is automatically closed.
    expect(safe.endsWith('```')).toBe(true)
  })

  test('buildOptimizeTaskInput creates a private task with research, sources, and safe raisedBy', () => {
    const answer = {
      summary: 'Rebuilds dominate test time.',
      options: [
        {
          id: 'opt-1',
          title: 'Use cargo-nextest',
          how: 'Run each test binary in parallel.',
          effort: 'Medium',
          saving: '2 min',
          risk: 'Shared temp paths fail.',
          sources: ['https://nexte.st/', 'Cargo.toml'],
        },
      ],
      sources: ['https://nexte.st/', 'https://doc.rust-lang.org/'],
    }
    const outcome = {
      optimize_id: 'opt-1',
      run: 'r-1',
      phase: 'implement',
      step: 'Bash · cargo',
      end: { type: 'finished' as const, answer },
      cost: { type: 'reported' as const, cost: { amount: 0.15, currency: 'USD' } },
      quality: 'exact' as const,
      duration_ms: 4200,
      files_read: 3,
      web_searches: 1,
      budget_from_repo: false,
    }
    const scratchInput = buildOptimizeTaskInput({
      board: 'b-alpha',
      run: 'r-1',
      phase: 'implement',
      step: 'Bash · cargo',
      facts: '2 calls, 80.0 s in all.',
      epic: 'ep-001-aa',
      runTaskKeys: ['scratch:1'],
      outcome,
      answer,
      option: answer.options[0]!,
    })
    expect(scratchInput.root).toBe('private')
    expect(scratchInput.kind).toBe('task')
    expect(scratchInput.epic).toBe('ep-001-aa')
    expect(scratchInput.title).toContain('Use cargo-nextest')
    const notes = String(scratchInput.args?.notes ?? '')
    expect(notes).toContain('Saving: 2 min')
    expect(notes).toContain('Effort: Medium')
    expect(notes).toContain('Risk: Shared temp paths fail.')
    expect(notes).toContain('2 calls, 80.0 s in all.')
    expect(notes).toContain('[nexte.st](https://nexte.st/)')
    expect(notes).toContain('`Cargo.toml`')
    expect(notes).toContain('[doc.rust-lang.org](https://doc.rust-lang.org/)')
    expect(notes.toLowerCase()).not.toContain('bake-off')
    expect(scratchInput.args?.raisedBy).toBeUndefined()
    expect(scratchInput.args?.run).toBe('r-1')

    const itemInput = buildOptimizeTaskInput({
      board: 'b-alpha',
      run: 'r-1',
      phase: 'implement',
      step: 'Bash · cargo',
      facts: '2 calls, 80.0 s in all.',
      epic: 'ep-001-aa',
      runTaskKeys: ['plan:ts-0042-aa'],
      outcome,
      answer,
      option: answer.options[0]!,
    })
    expect(itemInput.args?.raisedBy).toBe('ts-0042-aa')
  })

  test('buildOptimizeCommsSession names step, run, and phase and stores what was seen and sources in notes', () => {
    const answer = {
      summary: 'Two options found.',
      options: [
        {
          id: 'opt-1',
          title: 'Use cargo-nextest',
          how: 'Run each test binary in parallel.',
          effort: 'Medium',
          saving: '2 min',
          risk: 'Shared temp paths fail.',
          sources: ['https://nexte.st/'],
        },
        {
          id: 'opt-2',
          title: 'Enable sccache',
          how: 'Cache compiled crates.',
          effort: 'Small',
          saving: '1 min',
          risk: 'Cold cache overhead.',
          sources: ['Cargo.toml'],
        },
      ],
    }
    const outcome = {
      optimize_id: 'opt-1',
      run: 'r-1',
      phase: 'implement',
      step: 'Bash · cargo',
      end: { type: 'finished' as const, answer },
      cost: { type: 'not_reported' as const },
      quality: 'unreported' as const,
      duration_ms: 3000,
      files_read: 2,
      web_searches: 1,
      budget_from_repo: false,
    }
    const { session, note } = buildOptimizeCommsSession({
      run: 'r-1',
      phase: 'implement',
      step: 'Bash · cargo',
      facts: '1 call, 80.0 s in all (90% of tool time).',
      outcome,
      answer,
      pickedIds: new Set(['opt-1']),
      nowMs: 1_700_000_000_000,
    })
    expect(session.title).toBe('Optimize: Bash · cargo (r-1 · implement)')
    expect(note.purpose).toContain('Bash · cargo')
    expect(note.body).toContain('What you saw')
    expect(note.body).toContain('80.0 s in all')
    expect(note.body).toContain('Use cargo-nextest')
    expect(note.body).toContain('(picked)')
    expect(note.body).toContain('nexte.st')
    expect(note.body).toContain('Cargo.toml')
    expect(note.body.toLowerCase()).not.toContain('bake-off')

    const store = memoryStore()
    addSavedSession(store, 'b-alpha', session)
    expect(readSavedSessions(store, 'b-alpha')).toEqual([session])
    expect(readSavedSessions(store, 'b-other')).toEqual([])
  })
})
