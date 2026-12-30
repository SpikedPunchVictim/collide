// Two fixtures per detector (fires / does not fire) for the seven 0.13 context waste detectors (ts-0443-yp).
import { describe, expect, test } from 'vitest'
import {
  type PhaseContext,
  detectColdReturn,
  detectCompactionMidTask,
  detectHeavyStart,
  detectHookFailedOpen,
  detectMissingTool,
  detectOversizedToolOutput,
  detectPhaseContext,
  detectRepeatedFailingCommand,
  summarizePhaseContext,
} from '../src/runs/context.ts'

const empty: PhaseContext = {}

describe('cold_return detector', () => {
  test('fires on a cold return and estimates fresh-start token saving with formula', () => {
    const finding = detectColdReturn({
      start_weight: 15_000,
      cold_returns: [{ cause: 'usage_limit', idle_ms: 3_720_000, wall_ms: 10_000, context_before: 65_000 }],
    })
    expect(finding).not.toBeNull()
    expect(finding!.detector).toBe('cold_return')
    expect(finding!.summary).toContain('usage_limit')
    expect(finding!.measuredCost).toEqual({ label: 'measured', text: '62.0 m idle, 65,000 tokens to rewrite' })
    expect(finding!.estimatedSaving.label).toBe('estimated')
    expect(finding!.estimatedSaving.text).toBe('up to 50,000 tokens')
    expect(finding!.estimatedSaving.how).toContain('sum(max(0, context_before - start_weight))')
  })

  test('does not fire when there are no cold returns', () => {
    expect(detectColdReturn(empty)).toBeNull()
  })

  test('keeps saving unknown rather than zero when context_before or start_weight is missing', () => {
    const finding = detectColdReturn({
      cold_returns: [{ cause: 'queue_wait', idle_ms: 3_900_000, wall_ms: 10_000 }],
    })
    expect(finding!.measuredCost.text).toContain('rewrite context unknown')
    expect(finding!.estimatedSaving.text).toBe('unknown')
    expect(finding!.estimatedSaving.how).toContain('context_before')
  })
})

describe('heavy_start detector', () => {
  test('fires when start weight exceeds 20,000 tokens and estimates saving against S9 clean baseline', () => {
    const finding = detectHeavyStart({ start_weight: 31_200 })
    expect(finding).not.toBeNull()
    expect(finding!.detector).toBe('heavy_start')
    expect(finding!.measuredCost).toEqual({ label: 'measured', text: '31,200 tokens on the first response' })
    expect(finding!.estimatedSaving.label).toBe('estimated')
    expect(finding!.estimatedSaving.text).toBe('16,800 tokens per phase start')
    expect(finding!.estimatedSaving.how).toContain('14,400')
  })

  test('does not fire on a clean start weight or when unrecorded', () => {
    expect(detectHeavyStart({ start_weight: 18_800 })).toBeNull()
    expect(detectHeavyStart({ start_weight: 20_000 })).toBeNull()
    expect(detectHeavyStart(empty)).toBeNull()
  })
})

describe('compaction_mid_task detector', () => {
  test('fires when a compaction landed mid-task and reports duration, cost and rebuilt tokens', () => {
    const finding = detectCompactionMidTask({
      compactions: [
        {
          trigger: 'auto',
          tokens_before: 120_000,
          tokens_after: 33_000,
          duration_ms: 10_500,
          mid_task: true,
          wall_ms: 5_000,
          cost: { amount: 0.04, currency: 'USD' },
        },
      ],
    })
    expect(finding).not.toBeNull()
    expect(finding!.detector).toBe('compaction_mid_task')
    expect(finding!.measuredCost).toEqual({
      label: 'measured',
      text: '10.5 s, $0.0400 (API-equivalent), 33,000 tokens remaining after compaction',
    })
    expect(finding!.estimatedSaving.label).toBe('estimated')
    expect(finding!.estimatedSaving.text).toBe('10.5 s, $0.0400, 33,000 tokens rebuilt')
    expect(finding!.estimatedSaving.how).toContain('compaction duration')
  })

  test('does not fire when compactions were not mid-task or there were none', () => {
    expect(
      detectCompactionMidTask({
        compactions: [{ trigger: 'manual', mid_task: false, wall_ms: 2_000, duration_ms: 4_000 }],
      }),
    ).toBeNull()
    expect(detectCompactionMidTask(empty)).toBeNull()
  })
})

describe('oversized_tool_output detector', () => {
  test('fires on cut/dropped outputs and estimates lower-bound token saving from wrapper bytes', () => {
    const finding = detectOversizedToolOutput({
      oversized_outputs: [
        { call_id: 'c1', tool: 'Bash', bytes: 2_294, duration_ms: 1_500 },
        { call_id: 'c2', tool: 'mcp__big', bytes: 1_458, duration_ms: 500 },
      ],
    })
    expect(finding).not.toBeNull()
    expect(finding!.detector).toBe('oversized_tool_output')
    expect(finding!.measuredCost).toEqual({
      label: 'measured',
      text: '3,752 bytes kept in context, 2.0 s',
    })
    expect(finding!.estimatedSaving.label).toBe('estimated')
    expect(finding!.estimatedSaving.text).toBe('at least 938 tokens')
    expect(finding!.estimatedSaving.how).toContain('3,752 / 4')
  })

  test('does not fire when no tool output was oversized', () => {
    expect(detectOversizedToolOutput(empty)).toBeNull()
  })
})

describe('repeated_failing_command detector', () => {
  test('fires when the same reduced command failed at least twice and estimates retry time saved', () => {
    const finding = detectRepeatedFailingCommand({
      repeated_failures: [{ command: 'cargo test', failures: 3, repeated_ms: 8_400 }],
    })
    expect(finding).not.toBeNull()
    expect(finding!.detector).toBe('repeated_failing_command')
    expect(finding!.summary).toContain('cargo test (3×)')
    expect(finding!.measuredCost).toEqual({ label: 'measured', text: '8.4 s across 2 retries' })
    expect(finding!.estimatedSaving.label).toBe('estimated')
    expect(finding!.estimatedSaving.text).toBe('8.4 s')
    expect(finding!.estimatedSaving.how).toContain('failures − 1')
  })

  test('does not fire when no command repeated a failure', () => {
    expect(detectRepeatedFailingCommand({ repeated_failures: [{ command: 'cargo test', failures: 1 }] })).toBeNull()
    expect(detectRepeatedFailingCommand(empty)).toBeNull()
  })
})

describe('failed_open detector', () => {
  test('fires on hook failed-open findings and estimates turn cost avoided', () => {
    const finding = detectHookFailedOpen({
      findings: [
        {
          detector: 'failed_open',
          name: 'PreToolUse:Bash',
          event: 'PreToolUse',
          tool_call_id: 'c1',
          cause: 'exit_error',
          cost: { amount: 0.12, currency: 'USD' },
          cost_basis: 'turn',
        },
      ],
    })
    expect(finding).not.toBeNull()
    expect(finding!.detector).toBe('failed_open')
    expect(finding!.summary).toContain('PreToolUse:Bash')
    expect(finding!.measuredCost).toEqual({ label: 'measured', text: '$0.1200 across affected turn (turn basis)' })
    expect(finding!.estimatedSaving.label).toBe('estimated')
    expect(finding!.estimatedSaving.text).toBe('up to $0.1200')
    expect(finding!.estimatedSaving.how).toContain('reported turn costs')
  })

  test('does not fire when there are no failed_open findings', () => {
    expect(
      detectHookFailedOpen({
        findings: [{ detector: 'missing_tool', cause: 'missing_tool', cost_basis: 'turn' }],
      }),
    ).toBeNull()
    expect(detectHookFailedOpen(empty)).toBeNull()
  })

  test('deduplicates turn-basis costs within the same turn and sums distinct turns', () => {
    const sameTurn = detectHookFailedOpen({
      findings: [
        {
          detector: 'failed_open',
          turn: 3,
          name: 'PreToolUse:Bash',
          event: 'PreToolUse',
          tool_call_id: 'c1',
          cause: 'exit_error',
          cost: { amount: 0.12, currency: 'USD' },
          cost_basis: 'turn',
        },
        {
          detector: 'failed_open',
          turn: 3,
          name: 'PreToolUse:Read',
          event: 'PreToolUse',
          tool_call_id: 'c2',
          cause: 'exit_error',
          cost: { amount: 0.12, currency: 'USD' },
          cost_basis: 'turn',
        },
      ],
    })
    expect(sameTurn!.summary).toContain('2 tool calls')
    expect(sameTurn!.measuredCost.text).toBe('$0.1200 across affected turn (turn basis)')
    expect(sameTurn!.estimatedSaving.text).toBe('up to $0.1200')

    const twoTurns = detectHookFailedOpen({
      findings: [
        {
          detector: 'failed_open',
          turn: 3,
          name: 'PreToolUse:Bash',
          cause: 'exit_error',
          cost: { amount: 0.12, currency: 'USD' },
          cost_basis: 'turn',
        },
        {
          detector: 'failed_open',
          turn: 4,
          name: 'PreToolUse:Bash',
          cause: 'exit_error',
          cost: { amount: 0.08, currency: 'USD' },
          cost_basis: 'turn',
        },
      ],
    })
    expect(twoTurns!.measuredCost.text).toBe('$0.2000 across affected turns (turn basis)')
    expect(twoTurns!.estimatedSaving.text).toBe('up to $0.2000')
  })
})

describe('missing_tool detector', () => {
  test('fires on missing_tool findings and estimates wasted turn cost saved', () => {
    const finding = detectMissingTool({
      findings: [
        {
          detector: 'missing_tool',
          tool_call_id: 'c9',
          cause: 'missing_tool',
          cost: { amount: 0.05, currency: 'USD' },
          cost_basis: 'turn',
        },
      ],
    })
    expect(finding).not.toBeNull()
    expect(finding!.detector).toBe('missing_tool')
    expect(finding!.measuredCost).toEqual({ label: 'measured', text: '$0.0500 across affected turn (turn basis)' })
    expect(finding!.estimatedSaving.label).toBe('estimated')
    expect(finding!.estimatedSaving.text).toBe('up to $0.0500')
    expect(finding!.estimatedSaving.how).toContain('aligning the agent definition tools list')
  })

  test('does not fire when there are no missing_tool findings', () => {
    expect(
      detectMissingTool({
        findings: [{ detector: 'failed_open', cause: 'no_verdict', cost_basis: 'turn' }],
      }),
    ).toBeNull()
    expect(detectMissingTool(empty)).toBeNull()
  })

  test('deduplicates turn-basis costs within the same turn and sums distinct turns', () => {
    const sameTurn = detectMissingTool({
      findings: [
        {
          detector: 'missing_tool',
          turn: 7,
          tool_call_id: 'c1',
          cause: 'missing_tool',
          cost: { amount: 0.05, currency: 'USD' },
          cost_basis: 'turn',
        },
        {
          detector: 'missing_tool',
          turn: 7,
          tool_call_id: 'c2',
          cause: 'missing_tool',
          cost: { amount: 0.05, currency: 'USD' },
          cost_basis: 'turn',
        },
      ],
    })
    expect(sameTurn!.summary).toContain('2 calls')
    expect(sameTurn!.measuredCost.text).toBe('$0.0500 across affected turn (turn basis)')
    expect(sameTurn!.estimatedSaving.text).toBe('up to $0.0500')

    const twoTurns = detectMissingTool({
      findings: [
        {
          detector: 'missing_tool',
          turn: 7,
          tool_call_id: 'c1',
          cause: 'missing_tool',
          cost: { amount: 0.05, currency: 'USD' },
          cost_basis: 'turn',
        },
        {
          detector: 'missing_tool',
          turn: 8,
          tool_call_id: 'c2',
          cause: 'missing_tool',
          cost: { amount: 0.07, currency: 'USD' },
          cost_basis: 'turn',
        },
      ],
    })
    expect(twoTurns!.measuredCost.text).toBe('$0.1200 across affected turns (turn basis)')
    expect(twoTurns!.estimatedSaving.text).toBe('up to $0.1200')
  })
})

describe('detectPhaseContext & summarizePhaseContext', () => {
  test('runs all seven detectors in order', () => {
    const found = detectPhaseContext({
      start_weight: 30_000,
      peak_context: 90_000,
      compactions: [{ trigger: 'auto', mid_task: true, wall_ms: 1 }],
      cold_returns: [{ cause: 'usage_limit', idle_ms: 4_000_000, wall_ms: 2, context_before: 70_000 }],
      oversized_outputs: [{ call_id: 'o1', bytes: 2_000 }],
      repeated_failures: [{ command: 'npm test', failures: 2, repeated_ms: 3_000 }],
      findings: [
        { detector: 'failed_open', name: 'PreToolUse:Bash', cause: 'exit_error', cost_basis: 'turn' },
        { detector: 'missing_tool', tool_call_id: 'm1', cause: 'missing_tool', cost_basis: 'turn' },
      ],
    })
    expect(found.map((f) => f.detector)).toEqual([
      'cold_return',
      'heavy_start',
      'compaction_mid_task',
      'oversized_tool_output',
      'repeated_failing_command',
      'failed_open',
      'missing_tool',
    ])
  })

  test('returns null when a phase has no recorded context object', () => {
    expect(summarizePhaseContext({ phases: [{ phase: 'build' }] }, 'build')).toBeNull()
    expect(summarizePhaseContext({}, 'build')).toBeNull()
  })
})
