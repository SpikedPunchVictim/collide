// Waiting run questions (0.8, Question; ts-0391-ep): which tasks need a person's answer right now, and how the task
// drawer sends that answer back through the loop. A permission prompt is never a question.
import { createContext } from 'react'
import type { QueueItem, RunSummary } from '../loop/types.ts'

/** What the person may send to a waiting run question from the task drawer. */
export type DrawerQuestionAnswer =
  | { readonly type: 'text'; readonly text: string }
  | { readonly type: 'proceed' }
  | { readonly type: 'dismiss' }
  | { readonly type: 'stop' }
  | { readonly type: 'raise_cap'; readonly amountUsd: number }

/** Whether a Queue item is a run question (`ask_human` or `human_phase`), never a permission prompt. */
export function isRunQuestionItem(item: QueueItem): boolean {
  return item.run != null && (item.kind === 'ask_human' || item.kind === 'human_phase')
}

export const NONE_NEEDS_YOU: ReadonlySet<string> = new Set()

/**
 * The keys of the board's tasks that have a run waiting on a person's question (`ask_human` or `human_phase`).
 * Permission prompts and finished reviews are excluded. Runs absent from `runs` or without a matching board fail
 * closed so questions never leak across boards.
 */
export function needsYouTasks(
  board: string | null,
  runs: readonly RunSummary[],
  items: readonly QueueItem[],
): ReadonlySet<string> {
  if (board === null) return NONE_NEEDS_YOU
  const keys = new Set<string>()
  for (const item of items) {
    if (!isRunQuestionItem(item)) continue
    const run = runs.find((each) => each.id === item.run)
    if (run === undefined || run.board !== board) continue
    if (item.task != null) keys.add(item.task)
    for (const task of run.tasks) keys.add(task.key)
  }
  return keys.size === 0 ? NONE_NEEDS_YOU : keys
}

/**
 * The waiting run questions for one task on `board`, oldest first. Permission prompts, runs from other boards,
 * and runs absent from `runs` or lacking a matching board are never included (matching `needsYouTasks`).
 */
export function waitingQuestionsForTask(
  board: string | null,
  taskKey: string,
  runs: readonly RunSummary[],
  items: readonly QueueItem[],
): QueueItem[] {
  if (board === null) return []
  const runById = new Map(runs.map((run) => [run.id, run]))
  const onBoard = (run: RunSummary | undefined): run is RunSummary => run !== undefined && run.board === board
  const runIds = new Set(
    runs
      .filter((run) => onBoard(run) && run.tasks.some((task) => task.key === taskKey))
      .map((run) => run.id),
  )
  return items
    .filter((item) => {
      if (!isRunQuestionItem(item)) return false
      const run = item.run != null ? runById.get(item.run) : undefined
      if (!onBoard(run)) return false
      return item.task === taskKey || (item.run != null && runIds.has(item.run))
    })
    .sort((a, b) => a.since_ms - b.since_ms)
}

export const NeedsYouContext = createContext<ReadonlySet<string>>(NONE_NEEDS_YOU)

export interface WaitingQuestionsContextValue {
  readonly items: readonly QueueItem[]
  readonly runs: readonly RunSummary[]
  readonly sending: boolean
  readonly answering: string | null
  readonly onAnswer?: (item: QueueItem, answer: DrawerQuestionAnswer) => Promise<string | null>
}

export const NO_WAITING_QUESTIONS: WaitingQuestionsContextValue = {
  items: [],
  runs: [],
  sending: false,
  answering: null,
}

export const WaitingQuestionsContext = createContext<WaitingQuestionsContextValue>(NO_WAITING_QUESTIONS)
