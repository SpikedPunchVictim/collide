// Decision script for `collide/review` (plan revision 35; `docs/REVIEW_STRATEGY_BEST_PRACTICES.md`).
//
// Mirrors the seven-row `decide()` table and `evaluate_acceptance()` in `core/src/review_loop.rs`.
// Held to `core/src/review_loop.rs` row for row by `core/tests/collide_pack.rs`.
import { readFileSync, realpathSync } from 'node:fs'
import { rename, rm, writeFile } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

export type Severity = 'high' | 'medium' | 'low'
export type FindingVerdict = 'accepted' | 'dismissed'
export type FindingDestination = 'fix' | 'closing-fix' | 'carry' | 'dismissed'
export type AcceptanceStatus = 'met' | 'unmet' | 'unverified'

export interface ReviewFinding {
  id: string
  claim: string
  evidence: string
  severity: Severity
  blocking: boolean
  producer: string
  found_by: string[]
  verdict: FindingVerdict
  destination: FindingDestination
  reverses?: string | null
  missed_in?: number | null
}

export interface ReviewChainState {
  round: number
  budget: number
  clean_rounds_required: number
  consecutive_clean_rounds: number
  closing_fix_done: boolean
  closing_fix_changed_behavior: boolean
  closing_fix_reviewed: boolean
  last_round_findings: ReviewFinding[]
}

export interface AcceptanceItem {
  id: string
  text: string
  status: AcceptanceStatus
  evidence: string
}

export type DecisionToken =
  | 'fix'
  | 'closing_fix'
  | 'review'
  | 'acceptance'
  | 'ask_reversal'
  | 'ask_budget'
  | 'close'
  | 'ask_acceptance'
  | 'ask_missing_criteria'

export interface DecisionResult {
  token: DecisionToken
  reason: string
  findingIds?: string[]
  itemIds?: string[]
  round?: number
  budget?: number
}

/**
 * The seven-row decision table from `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` and `core/src/review_loop.rs::decide`.
 *
 * The first matching row wins:
 * 1. Accepted finding with `reverses` set -> `ask_reversal`
 * 2. Accepted blocking finding and `round >= budget` -> `ask_budget`
 * 3. Accepted blocking finding -> `fix`
 * 4. No closing fix yet and some accepted finding has destination `closing-fix` -> `closing_fix`
 * 5. Closing fix changed product behavior and no round has reviewed it yet -> `review`
 * 6. `consecutive_clean_rounds < clean_rounds_required` -> `review`
 * 7. Otherwise -> `acceptance`
 */
export function decide(state: ReviewChainState): DecisionResult {
  const accepted = state.last_round_findings.filter((f) => f.verdict === 'accepted')

  const reversals = accepted.filter((f) => f.reverses !== undefined && f.reverses !== null).map((f) => f.id)
  if (reversals.length > 0) {
    return {
      token: 'ask_reversal',
      reason: `accepted finding(s) would reverse an earlier decision: ${reversals.join(', ')}`,
      findingIds: reversals,
    }
  }

  const hasBlocking = accepted.some((f) => f.blocking)
  if (hasBlocking) {
    if (state.round >= state.budget) {
      return {
        token: 'ask_budget',
        reason: `blocking findings remain at round ${state.round} of budget ${state.budget}`,
        round: state.round,
        budget: state.budget,
      }
    }
    return {
      token: 'fix',
      reason: `accepted blocking finding(s) remain under budget (${state.round}/${state.budget})`,
    }
  }

  const hasClosingFix = accepted.some((f) => f.destination === 'closing-fix')
  if (!state.closing_fix_done && hasClosingFix) {
    return {
      token: 'closing_fix',
      reason: 'non-blocking in-range finding(s) assigned to closing-fix',
    }
  }

  if (state.closing_fix_done && state.closing_fix_changed_behavior && !state.closing_fix_reviewed) {
    return {
      token: 'review',
      reason: 'closing fix changed product behavior and requires a review round',
    }
  }

  if (state.consecutive_clean_rounds < state.clean_rounds_required) {
    return {
      token: 'review',
      reason: `consecutive clean rounds (${state.consecutive_clean_rounds}) < required (${state.clean_rounds_required})`,
    }
  }

  return {
    token: 'acceptance',
    reason: 'no blocking findings or pending closing fix; ready for acceptance check',
  }
}

/**
 * Mirrors `core/src/review_loop.rs::evaluate_acceptance`: empty criteria never passes by default.
 */
export function evaluateAcceptance(items: AcceptanceItem[]): DecisionResult {
  if (items.length === 0) {
    return {
      token: 'ask_missing_criteria',
      reason: 'task has no success criteria to check; acceptance never passes by default',
    }
  }
  const unmet = items.filter((item) => item.status !== 'met').map((item) => item.id)
  if (unmet.length > 0) {
    return {
      token: 'ask_acceptance',
      reason: `acceptance item(s) unmet or unverified: ${unmet.join(', ')}`,
      itemIds: unmet,
    }
  }
  return {
    token: 'close',
    reason: 'all acceptance items are met with evidence',
  }
}

interface HookPayload {
  mode?: 'decide' | 'acceptance'
  state?: ReviewChainState
  items?: AcceptanceItem[]
  statePath?: string
  closingFixPath?: string
  acceptancePath?: string
  phase?: string
}

function readJson<T>(path: string): T {
  return JSON.parse(readFileSync(path, 'utf8')) as T
}

function decideFromPayload(payload: HookPayload): DecisionResult {
  if (payload.mode === 'acceptance' || payload.phase === 'acceptance' || payload.items !== undefined || payload.acceptancePath !== undefined) {
    const items = payload.items ?? readJson<{ items: AcceptanceItem[] }>(payload.acceptancePath ?? '').items
    return evaluateAcceptance(items)
  }

  const baseState = payload.state ?? readJson<ReviewChainState>(payload.statePath ?? '')
  if (payload.closingFixPath !== undefined) {
    const closing = readJson<{ changedBehavior: boolean }>(payload.closingFixPath)
    return decide({
      ...baseState,
      closing_fix_done: true,
      closing_fix_changed_behavior: Boolean(closing.changedBehavior),
      closing_fix_reviewed: false,
    })
  }
  return decide(baseState)
}

async function readStdin(): Promise<string> {
  const chunks: Buffer[] = []
  for await (const chunk of process.stdin) chunks.push(chunk as Buffer)
  return Buffer.concat(chunks).toString('utf8')
}

async function writeResult(path: string, result: unknown): Promise<void> {
  const temp = join(dirname(path), `.${basename(path)}.${process.pid}.tmp`)
  try {
    await writeFile(temp, `${JSON.stringify(result)}\n`, { flag: 'wx' })
    await rename(temp, path)
  } catch (error) {
    await rm(temp, { force: true })
    throw error
  }
}

async function main(): Promise<void> {
  const resultPath = process.env.COLLIDE_RESULT
  if (!resultPath) {
    throw new Error('COLLIDE_RESULT is not set')
  }
  const raw = await readStdin()
  const payload = JSON.parse(raw) as HookPayload
  const decision = decideFromPayload(payload)
  await writeResult(resultPath, {
    status: 'ok',
    outputs: decision,
  })
}

const isEntrypoint = (() => {
  if (process.argv[1] === undefined) return false
  try {
    return realpathSync(fileURLToPath(import.meta.url)) === realpathSync(process.argv[1])
  } catch {
    return import.meta.url === pathToFileURL(process.argv[1]).href
  }
})()
if (isEntrypoint) {
  main().catch((error: unknown) => {
    const message = error instanceof Error ? error.message : String(error)
    process.stderr.write(`${message}\n`)
    process.exitCode = 1
  })
}
