// Phase context summary and the seven shape-only context waste detectors of 0.13 (ts-0443-yp).
// Missing figures are always `null` (rendered "unknown"), never zero. Projected savings are always
// labelled `estimated` with how they were worked out, and are never shown as measured.

import { countWords } from '../lib/format.ts'
import type * as G from '../owner/generated.ts'

export type PhaseRow = NonNullable<G.RunRecordResultOutput['phases']>[number]
export type PhaseContext = NonNullable<PhaseRow['context']>

export type DetectorId =
  | 'cold_return'
  | 'heavy_start'
  | 'compaction_mid_task'
  | 'oversized_tool_output'
  | 'repeated_failing_command'
  | 'failed_open'
  | 'missing_tool'

export interface MeasuredFigure {
  readonly label: 'measured'
  readonly text: string
}

export interface EstimatedSaving {
  readonly label: 'estimated'
  readonly text: string
  /** Plain explanation of the formula or reasoning behind the estimate. */
  readonly how: string
}

export interface ContextFinding {
  readonly detector: DetectorId
  readonly title: string
  readonly summary: string
  readonly measuredCost: MeasuredFigure
  readonly estimatedSaving: EstimatedSaving
}

export interface PhaseContextSummary {
  readonly startWeight: number | null
  readonly peakContext: number | null
  readonly compactions: readonly NonNullable<PhaseContext['compactions']>[number][]
  readonly coldReturns: readonly NonNullable<PhaseContext['cold_returns']>[number][]
  readonly findings: readonly ContextFinding[]
}

/**
 * Threshold above which a phase's start weight is flagged as heavy (tokens).
 * S9 measured `config: user` starts at 30.9–32.6K and `--setting-sources ""` at 14.4–18.8K.
 */
export const HEAVY_START_TOKENS = 20_000

/** Clean usable start-weight baseline measured in S9 (`--setting-sources ""` / `config: none`). */
export const CLEAN_START_BASELINE_TOKENS = 14_400

const BYTES_PER_TOKEN = 4
const UNKNOWN = 'unknown'

const tokens = (n: number) => `${countWords(n)} tokens`
const usd = (n: number) => `$${n.toFixed(4)}`
const minutes = (ms: number) => `${(ms / 60_000).toFixed(1)} m`
const seconds = (ms: number) => `${(ms / 1000).toFixed(1)} s`

/** Sum all numbers only when every entry is present; missing is never zero. */
function sumAll(values: readonly (number | null | undefined)[]): number | null {
  if (values.length === 0) return null
  let total = 0
  for (const v of values) {
    if (typeof v !== 'number' || !Number.isFinite(v)) return null
    total += v
  }
  return total
}

function sumUsd(costs: readonly ({ readonly amount: number; readonly currency: string } | null | undefined)[]): number | null {
  return sumAll(costs.map((c) => (c?.currency === 'USD' ? c.amount : null)))
}

/** 1. Cold return: cache expired during a wait longer than the cache TTL. */
export function detectColdReturn(ctx: PhaseContext): ContextFinding | null {
  const returns = ctx.cold_returns ?? []
  if (returns.length === 0) return null
  const causes = [...new Set(returns.map((r) => r.cause))].join(', ')
  const totalIdle = sumAll(returns.map((r) => r.idle_ms))
  const totalBefore = sumAll(returns.map((r) => r.context_before))
  const start = typeof ctx.start_weight === 'number' ? ctx.start_weight : null
  const saved =
    totalBefore !== null && start !== null
      ? returns.reduce((sum, r) => sum + Math.max(0, r.context_before! - start), 0)
      : null
  const costParts: string[] = []
  if (totalIdle !== null) costParts.push(`${minutes(totalIdle)} idle`)
  costParts.push(totalBefore === null ? 'rewrite context unknown' : `${tokens(totalBefore)} to rewrite`)
  return {
    detector: 'cold_return',
    title: 'Cold return',
    summary: `${countWords(returns.length)} cold return${returns.length === 1 ? '' : 's'} (${causes}).`,
    measuredCost: { label: 'measured', text: costParts.join(', ') },
    estimatedSaving: {
      label: 'estimated',
      text: saved === null ? UNKNOWN : `up to ${tokens(saved)}`,
      how:
        saved === null
          ? 'Needs context_before on every cold return and start_weight for the phase: sum(max(0, context_before - start_weight)) for a fresh session with a handoff note.'
          : `sum(max(0, context_before - start_weight)) with start weight ${tokens(start!)}: starting fresh with a handoff note pays start weight instead of rewriting the full context.`,
    },
  }
}

/** 2. Heavy start: first response's context exceeded the clean-start threshold. */
export function detectHeavyStart(ctx: PhaseContext): ContextFinding | null {
  const start = typeof ctx.start_weight === 'number' ? ctx.start_weight : null
  if (start === null || start <= HEAVY_START_TOKENS) return null
  const saving = Math.max(0, start - CLEAN_START_BASELINE_TOKENS)
  return {
    detector: 'heavy_start',
    title: 'Heavy start',
    summary: `Phase started at ${tokens(start)} (above ${tokens(HEAVY_START_TOKENS)} threshold).`,
    measuredCost: { label: 'measured', text: `${tokens(start)} on the first response` },
    estimatedSaving: {
      label: 'estimated',
      text: `${tokens(saving)} per phase start`,
      how: `start_weight (${countWords(start)}) − S9 clean-start baseline (${countWords(CLEAN_START_BASELINE_TOKENS)}, measured with config: none).`,
    },
  }
}

/** 3. Compaction mid-task: a compaction landed while a tool call was still open. */
export function detectCompactionMidTask(ctx: PhaseContext): ContextFinding | null {
  const mid = (ctx.compactions ?? []).filter((c) => c.mid_task)
  if (mid.length === 0) return null
  const durationMs = sumAll(mid.map((c) => c.duration_ms))
  const costUsd = sumUsd(mid.map((c) => c.cost))
  const rebuilt = sumAll(mid.map((c) => c.tokens_after))
  const costParts: string[] = []
  if (durationMs !== null) costParts.push(seconds(durationMs))
  if (costUsd !== null) costParts.push(`${usd(costUsd)} (API-equivalent)`)
  if (rebuilt !== null) costParts.push(`${tokens(rebuilt)} remaining after compaction`)
  const savingParts: string[] = []
  if (durationMs !== null) savingParts.push(seconds(durationMs))
  if (costUsd !== null) savingParts.push(usd(costUsd))
  if (rebuilt !== null) savingParts.push(`${tokens(rebuilt)} rebuilt`)
  return {
    detector: 'compaction_mid_task',
    title: 'Compaction mid-task',
    summary: `${countWords(mid.length)} compaction${mid.length === 1 ? '' : 's'} landed while a tool call was open.`,
    measuredCost: { label: 'measured', text: costParts.length === 0 ? UNKNOWN : costParts.join(', ') },
    estimatedSaving: {
      label: 'estimated',
      text: savingParts.length === 0 ? UNKNOWN : savingParts.join(', '),
      how: 'Sum of mid-task compaction duration, reported summarizer cost, and tokens_after that must be carried forward; avoided by compacting between tasks or adjusting the compaction window.',
    },
  }
}

/** 4. Oversized tool output: Bash persisted output or MCP exceeding max allowed tokens. */
export function detectOversizedToolOutput(ctx: PhaseContext): ContextFinding | null {
  const outputs = ctx.oversized_outputs ?? []
  if (outputs.length === 0) return null
  const totalBytes = sumAll(outputs.map((o) => o.bytes))
  const totalMs = sumAll(outputs.map((o) => o.duration_ms))
  const estTokens = totalBytes === null ? null : Math.ceil(totalBytes / BYTES_PER_TOKEN)
  const costParts: string[] = []
  costParts.push(totalBytes === null ? 'wrapper bytes unknown' : `${countWords(totalBytes)} bytes kept in context`)
  if (totalMs !== null) costParts.push(seconds(totalMs))
  return {
    detector: 'oversized_tool_output',
    title: 'Oversized tool output',
    summary: `${countWords(outputs.length)} tool output${outputs.length === 1 ? '' : 's'} hit the agent's inline cap and were cut or dropped.`,
    measuredCost: { label: 'measured', text: costParts.join(', ') },
    estimatedSaving: {
      label: 'estimated',
      text: estTokens === null ? UNKNOWN : `at least ${tokens(estTokens)}`,
      how:
        estTokens === null
          ? 'Needs context bytes kept on every oversized result: ceil(bytes / 4) tokens at ~4 bytes/token (original cut bytes are not stored).'
          : `ceil(${countWords(totalBytes!)} / ${BYTES_PER_TOKEN}) tokens at ~4 bytes/token; lower bound from the preview/error wrapper kept in context (full cut output bytes are not stored).`,
    },
  }
}

/** 5. Repeated failing command: the same reduced command failed again unchanged without being refused. */
export function detectRepeatedFailingCommand(ctx: PhaseContext): ContextFinding | null {
  const repeated = (ctx.repeated_failures ?? []).filter((r) => r.failures >= 2)
  if (repeated.length === 0) return null
  const wastedRetries = repeated.reduce((sum, r) => sum + (r.failures - 1), 0)
  const wastedMs = sumAll(repeated.map((r) => r.repeated_ms))
  const examples = repeated.map((r) => `${r.command} (${countWords(r.failures)}×)`).join(', ')
  return {
    detector: 'repeated_failing_command',
    title: 'Repeated failing command',
    summary: `${countWords(wastedRetries)} repeated identical failure${wastedRetries === 1 ? '' : 's'}: ${examples}.`,
    measuredCost: {
      label: 'measured',
      text: wastedMs === null ? UNKNOWN : `${seconds(wastedMs)} across ${countWords(wastedRetries)} retr${wastedRetries === 1 ? 'y' : 'ies'}`,
    },
    estimatedSaving: {
      label: 'estimated',
      text: wastedMs === null ? UNKNOWN : seconds(wastedMs),
      how: 'Sum of durations of identical failed attempts after the first (failures − 1 retries per command); avoided by changing approach before re-running unchanged.',
    },
  }
}

type FindingItem = NonNullable<PhaseContext['findings']>[number]

/**
 * Deduplicates turn-basis finding costs by `turn` so multiple findings in one turn count that turn's cost once.
 * Legacy/fixture items with `turn` absent stay unmerged so distinct unknown turns are never silently collapsed.
 */
function findingCostSummary(items: readonly FindingItem[]): { costUsd: number | null; turnCount: number } {
  const byTurn = new Map<number, FindingItem['cost'] | undefined>()
  const unkeyed: (FindingItem['cost'] | undefined)[] = []
  for (const f of items) {
    if (f.cost_basis === 'turn' && typeof f.turn === 'number') {
      const existing = byTurn.get(f.turn)
      if (!byTurn.has(f.turn) || (existing == null && f.cost != null)) {
        byTurn.set(f.turn, f.cost)
      }
    } else {
      unkeyed.push(f.cost)
    }
  }
  const costs = [...byTurn.values(), ...unkeyed]
  return { costUsd: sumUsd(costs), turnCount: costs.length }
}

/** 6. Hook failed open: a guard hook errored/cancelled/gave no verdict and the tool ran anyway. */
export function detectHookFailedOpen(ctx: PhaseContext): ContextFinding | null {
  const items = (ctx.findings ?? []).filter((f) => f.detector === 'failed_open')
  if (items.length === 0) return null
  const { costUsd, turnCount } = findingCostSummary(items)
  const hooks = [...new Set(items.map((f) => f.name ?? f.event ?? f.cause))].join(', ')
  return {
    detector: 'failed_open',
    title: 'Hook failed open',
    summary: `${countWords(items.length)} tool call${items.length === 1 ? '' : 's'} ran after a hook failed open (${hooks}).`,
    measuredCost: {
      label: 'measured',
      text: costUsd === null ? UNKNOWN : `${usd(costUsd)} across affected turn${turnCount === 1 ? '' : 's'} (turn basis)`,
    },
    estimatedSaving: {
      label: 'estimated',
      text: costUsd === null ? UNKNOWN : `up to ${usd(costUsd)}`,
      how: 'Sum of reported turn costs for turns where a guard hook failed open; fixing the hook avoids unguarded execution and retry turns.',
    },
  }
}

/** 7. Missing tool: the model called a tool the session does not have. */
export function detectMissingTool(ctx: PhaseContext): ContextFinding | null {
  const items = (ctx.findings ?? []).filter((f) => f.detector === 'missing_tool')
  if (items.length === 0) return null
  const { costUsd, turnCount } = findingCostSummary(items)
  return {
    detector: 'missing_tool',
    title: 'Call to a missing tool',
    summary: `${countWords(items.length)} call${items.length === 1 ? '' : 's'} to a tool the session does not have.`,
    measuredCost: {
      label: 'measured',
      text: costUsd === null ? UNKNOWN : `${usd(costUsd)} across affected turn${turnCount === 1 ? '' : 's'} (turn basis)`,
    },
    estimatedSaving: {
      label: 'estimated',
      text: costUsd === null ? UNKNOWN : `up to ${usd(costUsd)}`,
      how: 'Sum of reported turn costs for turns that called a missing tool; aligning the agent definition tools list with the prompt avoids those wasted turns.',
    },
  }
}

const DETECTORS: readonly ((ctx: PhaseContext) => ContextFinding | null)[] = [
  detectColdReturn,
  detectHeavyStart,
  detectCompactionMidTask,
  detectOversizedToolOutput,
  detectRepeatedFailingCommand,
  detectHookFailedOpen,
  detectMissingTool,
]

/** Runs all seven 0.13 detectors over a phase's recorded context shapes. */
export function detectPhaseContext(ctx: PhaseContext): ContextFinding[] {
  const found: ContextFinding[] = []
  for (const detector of DETECTORS) {
    const finding = detector(ctx)
    if (finding !== null) found.push(finding)
  }
  return found
}

/**
 * Returns the context summary and detector findings for `phase` from a `run.record` result, or `null` when the phase
 * has no recorded context object yet (so the UI renders `unknown`, never zero).
 */
export function summarizePhaseContext(
  record: Pick<G.RunRecordResultOutput, 'phases'>,
  phase: string,
): PhaseContextSummary | null {
  const row = (record.phases ?? []).find((p) => p.phase === phase)
  const ctx = row?.context
  if (ctx == null) return null
  return {
    startWeight: typeof ctx.start_weight === 'number' ? ctx.start_weight : null,
    peakContext: typeof ctx.peak_context === 'number' ? ctx.peak_context : null,
    compactions: ctx.compactions ?? [],
    coldReturns: ctx.cold_returns ?? [],
    findings: detectPhaseContext(ctx),
  }
}
