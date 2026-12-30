// Pure helpers and state for the Optimize… dialog (ts-0448-az, ts-0449-mg; 0.11; notes 24, 27 and 28).
// Kept free of React so unit tests can assert reset behavior, checked option parsing, source link safety,
// and the Schedule / Discuss payloads.
import type { SavedCommsSession } from '../comms/kept.ts'
import { openableLink } from '../markdown/links.ts'
import type * as G from '../owner/generated.ts'
import { tailOf } from '../tasks/model.ts'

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
  | { readonly kind: 'done'; readonly outcome: OptimizeOutcome; readonly started: OptimizeStarted | null }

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

/** Unique, stable selection keys for every option even when raw ids duplicate or collide with `opt-N`. */
export function optimizeOptionKeys(options: readonly OptimizeOption[]): string[] {
  const used = new Set<string>()
  return options.map((option, index) => {
    const base = optimizeOptionId(option, index)
    let key = base
    let n = 2
    while (used.has(key)) {
      key = `${base}#${n}`
      n += 1
    }
    used.add(key)
    return key
  })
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

const TITLE_MAX = 200
const SECTION_TEXT_MAX = 8000
const RUN_MAX = 200
const EPIC_ID_RE = /^ep-[0-9]{3,}-[a-z]{2}$/
const ITEM_ID_RE = /^(ep|ts|pr|sp|qn)-[0-9]{3,}-[a-z]{2}$/
// eslint-disable-next-line no-control-regex
const TITLE_CONTROL_RE = /[\u0000-\u001f\u007f]/g
// eslint-disable-next-line no-control-regex
const SECTION_CONTROL_RE = /[\u0000-\u0008\u000b-\u001f\u007f]/g

/** Keeps a task or session title single-line, free of control chars, and within `collide/plan`'s limit. */
export function sanitizeTitle(raw: string): string {
  const cleaned = raw.replace(TITLE_CONTROL_RE, ' ').replace(/\s+/g, ' ').trim()
  return cleaned.slice(0, TITLE_MAX).trim() || 'Optimize task'
}

/**
 * Ensures text placed into a `collide/plan` section (`goal` or `notes`) has no forbidden control chars, no `#` or
 * `##` heading lines, no unclosed code fence, and fits within 8000 chars.
 */
export function sanitizeSectionText(raw: string): string {
  const lines = raw.replace(SECTION_CONTROL_RE, '').split('\n')
  let fence: { char: '`' | '~'; len: number } | null = null
  const safe = lines.map((line) => {
    const trimmed = line.replace(/^\s*##(\s|$)/, '###$1')
    const noH1 = fence === null ? trimmed.replace(/^\s*#(\s|$)/, '###$1') : trimmed
    const match = /^\s*(`{3,}|~{3,})/.exec(line)
    if (match !== null) {
      const marker = match[1]!
      const ch = marker[0] as '`' | '~'
      if (fence === null) {
        fence = { char: ch, len: marker.length }
      } else if (fence.char === ch && marker.length >= fence.len && line.trim() === marker) {
        fence = null
      }
    }
    return noH1
  })
  if (fence !== null) {
    safe.push((fence as { char: '`' | '~'; len: number }).char.repeat((fence as { char: '`' | '~'; len: number }).len))
  }
  let joined = safe.join('\n').trim()
  if (joined.length <= SECTION_TEXT_MAX) return joined
  const suffix = '\n…'
  // Reserve headroom for closing any code fence left open after truncation.
  const closeReserve = 16
  let truncated = joined.slice(0, Math.max(0, SECTION_TEXT_MAX - suffix.length - closeReserve)).trimEnd()
  let openFence: { char: '`' | '~'; len: number } | null = null
  for (const line of truncated.split('\n')) {
    const m = /^\s*(`{3,}|~{3,})/.exec(line)
    if (m === null) continue
    const marker = m[1]!
    const ch = marker[0] as '`' | '~'
    if (openFence === null) {
      openFence = { char: ch, len: marker.length }
    } else if (openFence.char === ch && marker.length >= openFence.len && line.trim() === marker) {
      openFence = null
    }
  }
  const closing =
    openFence === null ? '' : `\n${openFence.char.repeat(Math.min(openFence.len, closeReserve - 1))}`
  return `${truncated}${suffix}${closing}`.slice(0, SECTION_TEXT_MAX)
}

/** Deduplicated sources across an option and the top-level answer. */
export function uniqueSources(option: OptimizeOption, answer: OptimizeAnswer): string[] {
  const seen = new Set<string>()
  const out: string[] = []
  for (const src of [...option.sources, ...(answer.sources ?? [])]) {
    const trimmed = src.trim()
    if (trimmed === '' || seen.has(trimmed)) continue
    seen.add(trimmed)
    out.push(trimmed)
  }
  return out
}

function formatSourceMarkdown(source: string): string {
  const safe = safeSourceUrl(source)
  if (safe !== null) return `[${sourceLabel(source)}](${safe})`
  return `\`${source.replace(/`/g, '')}\``
}

/** Builds a concise summary of what was seen, falling back if `run.optimize`'s started payload is absent. */
export function buildOptimizeFacts(started: OptimizeStarted | null, outcome: OptimizeOutcome): string {
  if (started !== null && started.facts.trim() !== '') return started.facts.trim()
  const scope = outcome.phase == null ? 'whole run' : `phase ${outcome.phase}`
  return `${outcome.step} in ${outcome.run}'s ${scope}`
}

/**
 * Resolves the epic where Schedule files optimization tasks:
 * 1. The run's task's epic (when one of `runTaskKeys` belongs to an `ep-...` collection).
 * 2. Otherwise the first `kind === 'epic'` item on the board matching `^ep-[0-9]{3,}-[a-z]{2}$`.
 */
export function resolveScheduleEpic(
  tasks: readonly Pick<G.TaskOutput, 'key' | 'id' | 'kind' | 'collections'>[],
  runTaskKeys: readonly string[],
): string | null {
  const keySet = new Set(runTaskKeys)
  for (const item of tasks) {
    if (!keySet.has(item.key)) continue
    for (const col of item.collections) {
      const id = tailOf(col)
      if (EPIC_ID_RE.test(id)) return id
    }
  }
  for (const item of tasks) {
    const isEpic = item.kind === 'epic'
    if (!isEpic) continue
    const id = tailOf(item.id || item.key)
    if (EPIC_ID_RE.test(id)) return id
  }
  return null
}

function validRaisedBy(runTaskKeys: readonly string[]): string | undefined {
  for (const key of runTaskKeys) {
    const id = tailOf(key)
    if (ITEM_ID_RE.test(id)) return id
  }
  return undefined
}

export interface BuildOptimizeTaskInput {
  readonly board: string
  readonly run: string
  readonly phase: string | null
  readonly step: string
  readonly facts: string
  readonly epic: string
  readonly runTaskKeys: readonly string[]
  readonly outcome: OptimizeOutcome
  readonly answer: OptimizeAnswer
  readonly option: OptimizeOption
}

/** Builds the `task.create` payload for one picked Optimize option (filed in the private root). */
export function buildOptimizeTaskInput(input: BuildOptimizeTaskInput): G.TaskCreateParamsInput {
  const { board, run, phase, step, facts, epic, runTaskKeys, outcome, answer, option } = input
  const scope = phase === null ? 'whole run' : `phase ${phase}`
  const title = sanitizeTitle(`Faster ${step}: ${option.title}`)
  const goal = sanitizeSectionText(
    `${option.how}\n\nFound by Optimize on ${run}'s ${scope}. ${facts}`,
  )
  const sources = uniqueSources(option, answer)
  const meta = `${optimizeDurationWords(outcome.duration_ms)} · ${optimizeCostWords(outcome.cost)} · ${outcome.files_read} files read · ${outcome.web_searches} web searches`
  const noteLines = [
    `- Saving: ${option.saving}`,
    `- Effort: ${option.effort}`,
    `- Risk: ${option.risk}`,
    `- Step: ${step}`,
    `- Run: ${run} (${scope})`,
    `- What was seen: ${facts}`,
    `- Research: ${meta}`,
    ...(answer.summary ? [`- Summary: ${answer.summary}`] : []),
  ]
  if (sources.length > 0) {
    noteLines.push('', '### Sources', ...sources.map((src) => `- ${formatSourceMarkdown(src)}`))
  }
  const args: Record<string, unknown> = {
    goal,
    notes: sanitizeSectionText(noteLines.join('\n')),
  }
  const cleanRun = run.replace(TITLE_CONTROL_RE, '').trim()
  if (cleanRun !== '' && cleanRun.length <= RUN_MAX) {
    args.run = cleanRun
  }
  const raisedBy = validRaisedBy(runTaskKeys)
  if (raisedBy !== undefined) {
    args.raisedBy = raisedBy
  }
  return {
    board,
    kind: 'task',
    root: 'private',
    epic,
    title,
    args,
  }
}

export interface BuildOptimizeCommsInput {
  readonly run: string
  readonly phase: string | null
  readonly step: string
  readonly facts: string
  readonly outcome: OptimizeOutcome
  readonly answer: OptimizeAnswer
  readonly pickedIds: ReadonlySet<string>
  readonly nowMs?: number
}

/**
 * Builds the Comms session entry and initial Markdown notes for Discuss in Comms.
 * Names the step, run, and phase (or whole run), starts notes with what was seen, the research, and sources,
 * and omits Bake-off (Stage 15).
 */
export function buildOptimizeCommsSession(input: BuildOptimizeCommsInput): {
  readonly session: SavedCommsSession
  readonly note: { readonly purpose: string; readonly body: string }
} {
  const { run, phase, step, facts, outcome, answer, pickedIds, nowMs = Date.now() } = input
  const cleanStep = step.replace(TITLE_CONTROL_RE, ' ').replace(/\s+/g, ' ').trim()
  const cleanRun = run.replace(TITLE_CONTROL_RE, ' ').replace(/\s+/g, ' ').trim()
  const cleanPhase = phase === null ? null : phase.replace(TITLE_CONTROL_RE, ' ').replace(/\s+/g, ' ').trim()
  const phaseLabel = cleanPhase === null || cleanPhase === '' ? 'whole run' : cleanPhase
  const scope = cleanPhase === null || cleanPhase === '' ? 'whole run' : `phase ${cleanPhase}`
  const title = `Optimize: ${cleanStep} (${cleanRun} · ${phaseLabel})`
  const purpose = `Find a faster way to run ${cleanStep}. Opened from Optimize on ${cleanRun} (${scope}).`
  const meta = `${optimizeDurationWords(outcome.duration_ms)} · ${optimizeCostWords(outcome.cost)} · ${outcome.files_read} files read · ${outcome.web_searches} web searches`

  const allSources: string[] = []
  const seenSources = new Set<string>()
  const pushSource = (src: string) => {
    const trimmed = src.trim()
    if (trimmed === '' || seenSources.has(trimmed)) return
    seenSources.add(trimmed)
    allSources.push(trimmed)
  }
  for (const option of answer.options) {
    for (const src of option.sources) pushSource(src)
  }
  for (const src of answer.sources ?? []) pushSource(src)

  const bodyLines = [
    `- Optimize on \`${cleanRun}\`, ${scope}.`,
    `- Step: \`${cleanStep}\``,
    '',
    '### What you saw',
    `- ${facts}`,
    `- ${meta}`,
    '',
    '### Research',
    ...(answer.summary ? [answer.summary, ''] : []),
    ...answer.options.map((option, index) => {
      const id = optimizeOptionId(option, index)
      const pickedMark = pickedIds.has(id) ? ' (picked)' : ''
      return `- ${index + 1}. **${option.title}**${pickedMark}: saves ${option.saving}. Effort: ${option.effort}. Risk: ${option.risk}. ${option.how}`
    }),
  ]
  if (allSources.length > 0) {
    bodyLines.push('', '### Sources', ...allSources.map((src) => `- ${formatSourceMarkdown(src)}`))
  }

  const initialPrompt = `Find a faster way to run \`${cleanStep}\` in \`${cleanRun}\` (${scope}).`
  const replyLines = [
    ...(answer.summary ? [answer.summary, ''] : []),
    ...(answer.options.length === 0
      ? ['No faster options were reported.']
      : answer.options.map((option, index) => {
          const id = optimizeOptionId(option, index)
          const pickedMark = pickedIds.has(id) ? ' (picked)' : ''
          return `${index + 1}. **${option.title}**${pickedMark} — saves ${option.saving}, effort: ${option.effort}, risk: ${option.risk}. ${option.how}`
        })),
  ]

  const session: SavedCommsSession = {
    id: `optimize:${cleanRun}:${phaseLabel}:${cleanStep}:${nowMs}`,
    title,
    createdAt: nowMs,
    origin: {
      what: 'optimize',
      run: cleanRun,
      phase: cleanPhase === '' ? null : cleanPhase,
      step: cleanStep,
      facts,
      ...(answer.summary ? { summary: answer.summary } : {}),
    },
    initialPrompt,
    initialReply: replyLines.join('\n'),
  }
  return { session, note: { purpose, body: bodyLines.join('\n') } }
}
