// What a run left for the person (ts-0240-fu; ts-0390-zc; 0.10, Follow-ups and Task flow): the items its agent filed,
// which are in the board's private root and in no branch and no diff, and the plan items its branch adds. The Queue's
// review card lists them, shows any fold lines added to the run's task after start, and answers them with Keep, Fold
// into…, Carry, Dismiss, or Resolve (for questions).
import { decisionText } from '../drawer/decisions.ts'
import { type OwnerClient, toOwnerError } from '../owner/client.ts'
import type { TaskOutput } from '../owner/generated.ts'
import {
  dismissChangedWords,
  foldChangedWords,
  keepChangedWords,
  resolveChangedWords,
} from './words.ts'
import type { DiffResult, FoldedLine, FollowUp, RunSummary } from './types.ts'

/** The longest description of a follow-up the card shows. */
const BRIEF_MAX = 120

/** The id at the start of a plan item's file name: the plan pack's own rule (`FILE_ID` in `packs/plan/src/ids.ts`). */
const FILE_ID = /^([a-z]{2}-[0-9]{3,}-[a-z]{2})(?:-.*)?\.md$/

/** The exact format written by `FOLD_LINE` in `packs/plan/src/fold.ts`. */
const FOLD_LINE_RE = /^- \(folded in (\d{4}-\d{2}-\d{2})\) ([a-z]{2}-[0-9]{3,}-[a-z]{2}): (.+)$/

/** The `suggest` values of 0.10's Task flow. */
const FOLD_SUGGEST_RE = /^fold:([a-z]{2}-[0-9]{3,}-[a-z]{2})$/

export type ParsedSuggest =
  | { readonly kind: 'keep' }
  | { readonly kind: 'carry' }
  | { readonly kind: 'dismiss' }
  | { readonly kind: 'fold'; readonly into: string }

/** Parses a follow-up's `suggest` field, or null when absent or not one of the four forms. */
export function parseSuggest(value: string | null | undefined): ParsedSuggest | null {
  if (typeof value !== 'string') return null
  const trimmed = value.trim()
  if (trimmed === 'keep' || trimmed === 'carry' || trimmed === 'dismiss') return { kind: trimmed }
  const fold = FOLD_SUGGEST_RE.exec(trimmed)
  return fold === null ? null : { kind: 'fold', into: fold[1]! }
}

/** The id a path would carry as a plan item's file, or null when its name does not start as one does. */
export function planFileId(path: string): string | null {
  return FILE_ID.exec(path.slice(path.lastIndexOf('/') + 1))?.[1] ?? null
}

/** The filter of `task.list` that keeps the items whose `run` is one of `runs`. */
export function runsFilter(runs: readonly string[]): string {
  return `has(fields.run) && fields.run in ${JSON.stringify(runs)}`
}

/** Whether a follow-up is still open (neither done/resolved nor dropped/folded/dismissed). */
export function isOpenFollowUp(followUp: FollowUp): boolean {
  const category = followUp.category ?? 'ready'
  return category !== 'done' && category !== 'dropped'
}

/** Whether a follow-up is a task (items with no explicit kind default to task). */
export function isTaskFollowUp(followUp: FollowUp): boolean {
  return followUp.kind == null || followUp.kind === 'task'
}

/** Splits selected open private follow-ups into all active keys and the subset that are tasks. */
export function batchSelection(
  openPrivate: readonly FollowUp[],
  selectedKeys: readonly string[],
): { readonly activeSelected: readonly string[]; readonly selectedTaskKeys: readonly string[] } {
  const activeSelected = selectedKeys.filter((key) => openPrivate.some((each) => each.key === key))
  const selectedTaskKeys = openPrivate
    .filter((each) => activeSelected.includes(each.key) && isTaskFollowUp(each))
    .map((each) => each.key)
  return { activeSelected, selectedTaskKeys }
}

/** How many of the open follow-ups are private still, which is what Accept asks about. */
export function unkept(followUps: readonly FollowUp[]): number {
  return followUps.filter((each) => each.where === 'private' && isOpenFollowUp(each)).length
}

const isHeading = (line: string) => /^#{1,6}\s/.test(line)

/** The first line of a text that says something, with its heading lines left out. */
const firstLine = (lines: readonly string[]): string | null => {
  for (const line of lines) {
    const text = line.trim()
    if (text !== '' && !isHeading(text)) return text
  }
  return null
}

/**
 * One line about an item: the first line of its Goal, or else the first line of its body that is not a heading.
 * Nothing for an item that says nothing yet, such as a task made with only a title.
 */
export function briefOf(body: string | null | undefined): string | null {
  if (body == null) return null
  const lines = body.split('\n')
  const goal = lines.findIndex((line) => /^##\s+(?:Goal|Question)\s*$/i.test(line.trim()))
  const inGoal = goal < 0 ? [] : lines.slice(goal + 1)
  const end = inGoal.findIndex(isHeading)
  const text = firstLine(end < 0 ? inGoal : inGoal.slice(0, end)) ?? firstLine(lines)
  if (text === null) return null
  return text.length > BRIEF_MAX ? `${text.slice(0, BRIEF_MAX - 1).trimEnd()}…` : text
}

/** The `FOLD_LINE` entries under a body's `## Success criteria` section. */
export function parseFoldLines(body: string | null | undefined): FoldedLine[] {
  if (body == null) return []
  const lines = body.split(/\r?\n/)
  const at = lines.findIndex((line) => /^## Success criteria[ \t]*$/.test(line))
  if (at < 0) return []
  const found: FoldedLine[] = []
  for (let i = at + 1; i < lines.length; i++) {
    const line = lines[i]!
    if (/^#{1,2}[ \t]/.test(line)) break
    const match = FOLD_LINE_RE.exec(line.trim())
    if (match !== null) {
      found.push({ line: line.trim(), date: match[1]!, id: match[2]!, title: match[3]! })
    }
  }
  return found
}

/**
 * Lines folded into a task's `## Success criteria` in the main checkout that were not present when the run started
 * (in the run's workspace checkout). Returns empty when there is no starting copy to compare against.
 */
export function foldedAfterStart(
  mainBody: string | null | undefined,
  startBody: string | null | undefined,
): FoldedLine[] {
  if (startBody == null) return []
  const before = new Set(parseFoldLines(startBody).map((each) => each.line))
  return parseFoldLines(mainBody).filter((each) => !before.has(each.line))
}

/** What a read of the follow-ups came to: the items, fold lines added after start, and any read problem in words. */
export interface FollowUpRead {
  readonly followUps: readonly FollowUp[]
  readonly problem: string | null
  readonly foldedAfterStart: readonly FoldedLine[]
}

export const NO_FOLLOW_UPS: FollowUpRead = { followUps: [], problem: null, foldedAfterStart: [] }

/** What the read needs of the run on the card. `board` and `task` are null for a run whose task is not found. */
export interface FollowUpAsk {
  readonly board: string | null
  readonly task: string | null
  readonly run: RunSummary
  readonly diff: DiffResult | null
}

const textField = (value: unknown): string | null => (typeof value === 'string' && value !== '' ? value : null)

/** A question's options with the recommended one placed first when it is among them. */
function orderedOptions(task: TaskOutput): { options: string[]; recommended: string | null } {
  const raw = task.fields?.options
  const list = Array.isArray(raw) ? raw.filter((each): each is string => typeof each === 'string' && each !== '') : []
  const rec = textField(task.fields?.recommended)
  if (rec !== null && list.includes(rec)) {
    return { options: [rec, ...list.filter((each) => each !== rec)], recommended: rec }
  }
  return { options: list, recommended: null }
}

/** Turns a read `TaskOutput` into the UI `FollowUp` shape with all 0.10 Task flow metadata. */
function toFollowUp(task: TaskOutput, body: string | null | undefined, where: FollowUp['where']): FollowUp {
  const { options, recommended } = orderedOptions(task)
  const foldedInto = task.links.find((link) => link.type === 'folded-into')?.to ?? null
  return {
    key: task.key,
    id: task.id,
    title: task.title,
    brief: briefOf(body),
    where,
    path: task.path ?? null,
    version: task.version,
    ...(task.kind == null ? {} : { kind: task.kind }),
    status: task.state.status,
    category: task.state.category,
    suggest: textField(task.fields?.suggest),
    ...(options.length === 0 ? {} : { options }),
    ...(recommended === null ? {} : { recommended }),
    decision: task.kind === 'question' ? decisionText(body) : null,
    reason: textField(task.fields?.reason),
    foldedInto,
  }
}

/**
 * The runs of this run's branch: a send-back is a new run of the same task in the same workspace, so the card lists
 * what every round left. A run with no task or no workspace has itself alone.
 */
async function runsOfBranch(owner: OwnerClient, board: string, task: string | null, run: RunSummary) {
  const workspace = run.workspace ?? null
  if (task === null || workspace === null) return [run.id]
  const { runs } = await owner.rpc('run.list', { board, task, limit: 200 })
  const same = runs.filter((each) => each.workspace === workspace).map((each) => each.id)
  return same.includes(run.id) ? same : [run.id, ...same]
}

/** The items whose `run` is one of `runs`, each once, in the order the daemon lists them. */
async function itemsOfRuns(owner: OwnerClient, board: string, runs: readonly string[]): Promise<TaskOutput[]> {
  const found = new Map<string, TaskOutput>()
  const filter = runsFilter(runs)
  let cursor: string | null | undefined
  do {
    const page = await owner.rpc('task.list', { board, filter, ...(cursor == null ? {} : { cursor }) })
    for (const task of page.tasks) found.set(task.key, task)
    cursor = page.next_cursor
  } while (cursor != null)
  return [...found.values()]
}

/** The items the agents of the run's branch filed: private ones, and ones a person kept that are not committed. */
async function filedByAgents(owner: OwnerClient, board: string, runs: readonly string[]): Promise<FollowUp[]> {
  const followUps: FollowUp[] = []
  for (const task of await itemsOfRuns(owner, board, runs)) {
    const { task: read } = await owner.rpc('task.get', { board, id: task.key })
    followUps.push(toFollowUp(read ?? task, read?.body, task.fields?.root === 'private' ? 'private' : 'kept'))
  }
  return followUps
}

/**
 * The plan items the branch adds. The diff names the files that Accept merges; a file whose name starts as a plan
 * file's does is looked up in the run's workspace, and counts only when the daemon reads an item at that very path.
 */
async function addedOnBranch(owner: OwnerClient, board: string, run: RunSummary, diff: DiffResult | null) {
  const workspace = run.workspace ?? null
  const followUps: FollowUp[] = []
  if (diff === null || workspace === null) return followUps
  for (const file of diff.files) {
    const id = file.status === 'added' ? planFileId(file.path) : null
    if (id === null) continue
    const { task } = await owner.rpc('task.get', { board, id: `plan:${id}`, checkout: workspace })
    if (task == null || task.path !== file.path) continue
    followUps.push(toFollowUp(task, task.body, 'branch'))
  }
  return followUps
}

/**
 * Reads any fold lines added to a `plan:` task after the run started by comparing the main checkout's copy against the
 * run's workspace copy. Non-plan tasks and runs with no workspace return empty without extra RPCs.
 */
export async function readFoldedAfterStart(
  owner: OwnerClient,
  board: string | null,
  task: string | null,
  workspace: string | null | undefined,
): Promise<FoldedLine[]> {
  if (board === null || task === null || !task.startsWith('plan:') || workspace == null) return []
  try {
    const [{ task: mainTask }, { task: startTask }] = await Promise.all([
      owner.rpc('task.get', { board, id: task }),
      owner.rpc('task.get', { board, id: task, checkout: workspace }),
    ])
    return foldedAfterStart(mainTask?.body, startTask?.body)
  } catch {
    return []
  }
}

/**
 * The follow-ups of the run on the card. A part the daemon cannot read is words in `problem`, and the other part
 * still shows: the card must not hide an item because another could not be read.
 */
export async function readFollowUps(owner: OwnerClient, ask: FollowUpAsk): Promise<FollowUpRead> {
  const { board } = ask
  if (board === null) return NO_FOLLOW_UPS
  const problems: string[] = []
  let filed: FollowUp[] = []
  let added: FollowUp[] = []
  try {
    filed = await filedByAgents(owner, board, await runsOfBranch(owner, board, ask.task, ask.run))
  } catch (failure) {
    problems.push(toOwnerError(failure).message)
  }
  try {
    added = await addedOnBranch(owner, board, ask.run, ask.diff)
  } catch (failure) {
    problems.push(toOwnerError(failure).message)
  }
  const folded = await readFoldedAfterStart(owner, board, ask.task, ask.run.workspace)
  const taken = new Set(filed.map((each) => each.key))
  const followUps = [...filed, ...added.filter((each) => !taken.has(each.key))]
  return {
    followUps,
    problem: problems.length === 0 ? null : problems.join(' '),
    foldedAfterStart: folded,
  }
}

/** Reads the run's plan task when it can carry a `carries` link to `targetId`, else null. */
async function readCarriesSource(
  owner: OwnerClient,
  board: string,
  runTaskKey: string | null,
  targetId: string,
): Promise<TaskOutput | null> {
  if (runTaskKey === null || !runTaskKey.startsWith('plan:')) return null
  const { task: runTask } = await owner.rpc('task.get', { board, id: runTaskKey })
  if (runTask == null) return null
  if (runTask.kind != null && runTask.kind !== 'task') return null
  if (runTask.id === targetId) return null
  return runTask
}

/** Writes a `carries` link from `runTask` to `targetId`, or returns null when skipped/succeeded. */
async function linkCarriesFromTask(
  owner: OwnerClient,
  board: string,
  runTask: TaskOutput | null,
  targetId: string,
): Promise<string | null> {
  if (runTask === null) return null
  const { result, queued } = await owner.rpc('task.apply', {
    board,
    apply: { op: 'link', id: runTask.key, version: runTask.version, args: { type: 'carries', to: targetId } },
  })
  if (result?.outcome === 'ok') return null
  if (result?.outcome === 'conflict') return `Collide could not link ${runTask.id} carries ${targetId}: it changed.`
  if (result?.outcome === 'refused') return result.message
  return queued?.reason ?? `Collide could not link ${runTask.id} carries ${targetId}.`
}

/**
 * Links `carries` from the run's plan task to `targetId` (0.10, Task flow: Carry and Fold from a run's review both
 * link `carries` from the run's item). Skips non-plan tasks, non-task items, and self-links.
 */
async function linkCarries(
  owner: OwnerClient,
  board: string,
  runTaskKey: string | null,
  targetId: string,
): Promise<string | null> {
  return linkCarriesFromTask(owner, board, await readCarriesSource(owner, board, runTaskKey, targetId), targetId)
}

/**
 * Keeps a private follow-up: the plan pack's `move`, as the person, with the version read. Null when it moved, else the
 * words to show. The daemon refuses `move` from a run's agent, not from the person.
 */
export async function keepInPlan(owner: OwnerClient, board: string, followUp: FollowUp): Promise<string | null> {
  const apply = { op: 'move', id: followUp.key, version: followUp.version }
  const { result, queued } = await owner.rpc('task.apply', { board, apply })
  if (result?.outcome === 'ok') return null
  if (result?.outcome === 'conflict') return keepChangedWords(followUp.id)
  if (result?.outcome === 'refused') return result.message
  return queued?.reason ?? `Collide could not keep ${followUp.id}.`
}

/**
 * Folds a follow-up task into `into` (0.10, Task flow): calls `fold` on the follow-up, then links `carries` from the
 * run's item to `into` when the run works on a different plan task. Refuses before folding if the run's task is shared
 * and the fold target is private, so a shared task never names a private item via `carries`.
 */
export async function foldInPlan(
  owner: OwnerClient,
  board: string,
  followUp: FollowUp,
  into: string,
  runTaskKey: string | null,
): Promise<string | null> {
  if (!isTaskFollowUp(followUp)) {
    return `${followUp.id} is not a task; only tasks can be folded.`
  }
  const target = into.trim()
  const runTask = await readCarriesSource(owner, board, runTaskKey, target)
  if (runTask !== null && runTask.fields?.root !== 'private') {
    const targetKey = target.startsWith('plan:') ? target : `plan:${target}`
    let targetTask: TaskOutput | null = null
    try {
      const reply = await owner.rpc('task.get', { board, id: targetKey })
      targetTask = reply.task ?? null
    } catch {
      targetTask = null
    }
    if (targetTask?.fields?.root === 'private') {
      return `${runTask.id} would link to ${targetTask.id}, which is private; keep ${targetTask.id} first, or fold into a task in the shared plan.`
    }
  }
  const apply = { op: 'fold', id: followUp.key, version: followUp.version, args: { into: target } }
  const { result, queued } = await owner.rpc('task.apply', { board, apply })
  if (result?.outcome === 'conflict') return foldChangedWords(followUp.id)
  if (result?.outcome === 'refused') return result.message
  if (result?.outcome !== 'ok') return queued?.reason ?? `Collide could not fold ${followUp.id} into ${target}.`
  return runTask?.id === followUp.id
    ? linkCarries(owner, board, runTaskKey, target)
    : linkCarriesFromTask(owner, board, runTask, target)
}

/**
 * Carries a private follow-up task (0.10, Task flow): Keep (`move`), plus a `carries` link from the run's item to the
 * kept task. Refuses non-task items before calling `keepInPlan` so questions stay private.
 */
export async function carryInPlan(
  owner: OwnerClient,
  board: string,
  followUp: FollowUp,
  runTaskKey: string | null,
): Promise<string | null> {
  if (!isTaskFollowUp(followUp)) {
    return `${followUp.id} is not a task; only tasks can be carried.`
  }
  const problem = await keepInPlan(owner, board, followUp)
  if (problem !== null) return problem
  return linkCarries(owner, board, runTaskKey, followUp.id)
}

/**
 * Dismisses a follow-up (0.10, Task flow): `setStatus` to `dropped`, leaving it private. A reason is included when
 * given and left out when blank so Dismiss applies without one.
 */
export async function dismissInPlan(
  owner: OwnerClient,
  board: string,
  followUp: FollowUp,
  reason?: string,
): Promise<string | null> {
  const trimmed = reason?.trim() ?? ''
  const args = trimmed === '' ? { status: 'dropped' } : { status: 'dropped', reason: trimmed }
  const apply = { op: 'setStatus', id: followUp.key, version: followUp.version, args }
  const { result, queued } = await owner.rpc('task.apply', { board, apply })
  if (result?.outcome === 'ok') return null
  if (result?.outcome === 'conflict') return dismissChangedWords(followUp.id)
  if (result?.outcome === 'refused') return result.message
  return queued?.reason ?? `Collide could not dismiss ${followUp.id}.`
}

/**
 * Resolves a follow-up question with `choice` (one of its options or the person's own words). In `collide/plan`, a
 * private question raised by a shared task is kept beside it in the same call.
 */
export async function resolveQuestionInPlan(
  owner: OwnerClient,
  board: string,
  followUp: FollowUp,
  choice: string,
): Promise<string | null> {
  const trimmed = choice.trim()
  if (trimmed === '') return 'Give an answer before resolving the question.'
  const apply = { op: 'resolve', id: followUp.key, version: followUp.version, args: { choice: trimmed } }
  const { result, queued } = await owner.rpc('task.apply', { board, apply })
  if (result?.outcome === 'ok') return null
  if (result?.outcome === 'conflict') return resolveChangedWords(followUp.id)
  if (result?.outcome === 'refused') return result.message
  return queued?.reason ?? `Collide could not answer ${followUp.id}.`
}
