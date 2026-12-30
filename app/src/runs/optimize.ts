// Pure helpers and state for the Optimize… dialog (ts-0448-az; 0.11; notes 24, 27 and 28).
// Kept free of React so unit tests can assert reset behavior, checked option parsing, and source link safety.
import { openableLink } from '../markdown/links.ts'
import type * as G from '../owner/generated.ts'

export type OptimizeAnswer = G.OptimizeOutcomeOutput['end'] extends infer E
  ? E extends { type: 'finished'; answer: infer A }
    ? A
    : never
  : never

export type OptimizeOption = OptimizeAnswer['options'][number]
export type OptimizeOutcome = G.OptimizeOutcomeOutput
export type OptimizeStarted = G.RunOptimizeResultOutput

export interface OptimizeFormState {
  readonly noSpendCap: boolean
  readonly noTimeLimit: boolean
  readonly webSearch: boolean
}

/** Always returns both lift checkboxes off and web search on: called every time the Optimize dialog opens. */
export function initialOptimizeForm(): OptimizeFormState {
  return { noSpendCap: false, noTimeLimit: false, webSearch: true }
}

export type OptimizePhase =
  | { readonly kind: 'form'; readonly form: OptimizeFormState; readonly error: string | null }
  | { readonly kind: 'starting'; readonly form: OptimizeFormState }
  | { readonly kind: 'running'; readonly started: OptimizeStarted }
  | { readonly kind: 'done'; readonly outcome: OptimizeOutcome }

export function initialOptimizePhase(): OptimizePhase {
  return { kind: 'form', form: initialOptimizeForm(), error: null }
}

/** Formats a source string as a clickable external link only if `openableLink` allows its scheme. */
export function safeSourceUrl(source: string): string | null {
  return openableLink(source)
}

export function sourceLabel(source: string): string {
  const url = safeSourceUrl(source)
  if (url === null) return source
  try {
    return new URL(url).host
  } catch {
    return source
  }
}

export function moneyLabel(amount: number, currency = 'USD'): string {
  if (currency !== 'USD') return `${amount} ${currency}`
  return `$${amount.toFixed(2)}`
}

export function optimizeCapWords(noSpendCap: boolean, repoBudgetUsd: number | null): string {
  if (noSpendCap) {
    return repoBudgetUsd === null
      ? 'No spend cap'
      : `No spend cap requested (repo budget ${moneyLabel(repoBudgetUsd)} still applies)`
  }
  return repoBudgetUsd === null ? 'Cap $0.50 (default)' : `Repo cap ${moneyLabel(repoBudgetUsd)}`
}

export function optimizeTimeWords(noTimeLimit: boolean): string {
  return noTimeLimit ? 'No time limit' : 'Default limit'
}

export function optimizeOptionId(option: OptimizeOption, index: number): string {
  const id = option.id?.trim()
  return id && id !== '' ? id : `opt-${index + 1}`
}

export function optimizeCostWords(cost: OptimizeOutcome['cost']): string {
  if (cost.type === 'reported') return moneyLabel(cost.cost.amount, cost.cost.currency)
  return 'cost not reported'
}

export function optimizeDurationWords(ms: number): string {
  if (ms < 1000) return `${ms} ms`
  if (ms < 60_000) return `${(ms / 1000).toFixed(1)} s`
  const secs = Math.round(ms / 1000)
  return `${Math.floor(secs / 60)} m ${secs % 60} s`
}

/** Client-side check matching `core/src/optimize.rs` so invalid answers are always labelled as such. */
export function checkOptimizeAnswer(value: unknown): { ok: true; answer: OptimizeAnswer } | { ok: false; problem: string } {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return { ok: false, problem: 'the answer is not a JSON object' }
  }
  const obj = value as Record<string, unknown>
  const allowedTop = new Set(['summary', 'options', 'sources'])
  for (const key of Object.keys(obj)) {
    if (!allowedTop.has(key)) return { ok: false, problem: `unknown field \`${key}\`` }
  }
  if (obj.summary !== undefined && (typeof obj.summary !== 'string' || obj.summary.trim() === '')) {
    return { ok: false, problem: 'summary must be a non-empty string' }
  }
  if (!Array.isArray(obj.options)) {
    return { ok: false, problem: 'options must be an array' }
  }
  if (obj.options.length === 0 && obj.summary === undefined) {
    return { ok: false, problem: 'the answer has no options and no summary' }
  }
  if (obj.sources !== undefined) {
    if (!Array.isArray(obj.sources) || obj.sources.some((s) => typeof s !== 'string' || s.trim() === '')) {
      return { ok: false, problem: 'sources must be an array of non-empty strings' }
    }
  }
  const allowedOpt = new Set(['id', 'title', 'how', 'effort', 'saving', 'risk', 'sources'])
  for (let i = 0; i < obj.options.length; i++) {
    const raw = obj.options[i]
    const n = i + 1
    if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
      return { ok: false, problem: `option ${n} is not an object` }
    }
    const opt = raw as Record<string, unknown>
    for (const key of Object.keys(opt)) {
      if (!allowedOpt.has(key)) return { ok: false, problem: `option ${n} has unknown field \`${key}\`` }
    }
    if (opt.id !== undefined && (typeof opt.id !== 'string' || opt.id.trim() === '')) {
      return { ok: false, problem: `option ${n} id must be a non-empty string` }
    }
    for (const field of ['title', 'how', 'effort', 'saving', 'risk'] as const) {
      if (typeof opt[field] !== 'string' || opt[field].trim() === '') {
        return { ok: false, problem: `option ${n} ${field} must not be empty` }
      }
    }
    if (!Array.isArray(opt.sources) || opt.sources.some((s) => typeof s !== 'string' || s.trim() === '')) {
      return { ok: false, problem: `option ${n} sources must be an array of non-empty strings` }
    }
  }
  return { ok: true, answer: value as OptimizeAnswer }
}
