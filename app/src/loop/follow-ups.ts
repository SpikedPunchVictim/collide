// What a run left for the person (ts-0240-fu; 0.10, Follow-ups): the items its agent filed, which are in the board's
// private root and in no branch and no diff, and the plan items its branch adds. The Loop page's review card lists them
// and keeps a private one in the plan. This reads them through the daemon as any caller does, with no new method: the
// plan provider's own reading gives the title and the body, and says whether an item is private.
import { type OwnerClient, toOwnerError } from '../owner/client.ts'
import type { TaskOutput } from '../owner/generated.ts'
import { keepChangedWords } from './words.ts'
import type { DiffResult, FollowUp, RunSummary } from './types.ts'

/** The longest description of a follow-up the card shows. */
const BRIEF_MAX = 120

/** The id at the start of a plan item's file name: the plan pack's own rule (`FILE_ID` in `packs/plan/src/ids.ts`). */
const FILE_ID = /^([a-z]{2}-[0-9]{3,}-[a-z]{2})(?:-.*)?\.md$/

/** The id a path would carry as a plan item's file, or null when its name does not start as one does. */
export function planFileId(path: string): string | null {
  return FILE_ID.exec(path.slice(path.lastIndexOf('/') + 1))?.[1] ?? null
}

/** The filter of `task.list` that keeps the items whose `run` is one of `runs`. */
export function runsFilter(runs: readonly string[]): string {
  return `has(fields.run) && fields.run in ${JSON.stringify(runs)}`
}

/** How many of the follow-ups are private still, which is what Accept asks about. */
export function unkept(followUps: readonly FollowUp[]): number {
  return followUps.filter((each) => each.where === 'private').length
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
  const goal = lines.findIndex((line) => /^##\s+Goal\s*$/i.test(line.trim()))
  const inGoal = goal < 0 ? [] : lines.slice(goal + 1)
  const end = inGoal.findIndex(isHeading)
  const text = firstLine(end < 0 ? inGoal : inGoal.slice(0, end)) ?? firstLine(lines)
  if (text === null) return null
  return text.length > BRIEF_MAX ? `${text.slice(0, BRIEF_MAX - 1).trimEnd()}…` : text
}

/** What a read of the follow-ups came to: the items, and in words why some could not be read. */
export interface FollowUpRead {
  readonly followUps: readonly FollowUp[]
  readonly problem: string | null
}

export const NO_FOLLOW_UPS: FollowUpRead = { followUps: [], problem: null }

/** What the read needs of the run on the card. `board` and `task` are null for a run whose task is not found. */
export interface FollowUpAsk {
  readonly board: string | null
  readonly task: string | null
  readonly run: RunSummary
  readonly diff: DiffResult | null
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
    followUps.push({
      key: task.key,
      id: task.id,
      title: task.title,
      brief: briefOf(read?.body),
      where: task.fields?.root === 'private' ? 'private' : 'kept',
      path: task.path ?? null,
      version: task.version,
    })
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
    followUps.push({
      key: task.key,
      id: task.id,
      title: task.title,
      brief: briefOf(task.body),
      where: 'branch',
      path: task.path,
      version: task.version,
    })
  }
  return followUps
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
  const taken = new Set(filed.map((each) => each.key))
  const followUps = [...filed, ...added.filter((each) => !taken.has(each.key))]
  return { followUps, problem: problems.length === 0 ? null : problems.join(' ') }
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
