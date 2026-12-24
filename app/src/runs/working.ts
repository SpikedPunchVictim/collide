// Which runs an agent works on now (ts-0546-bw): what their cards and stages move their border for (`atwork` in
// `index.css`). A run that is paused, waits for an answer, has gone quiet or is over is still.
import { createContext } from 'react'
import type { QueueItem, RunSummary } from '../loop/types.ts'

/** An agent that has written nothing for this long may be stuck. */
export const QUIET_MS = 10 * 60_000

/** Whether the run says it works and its agent has been silent. A run with no output yet is counted from its start. */
export function isQuiet(run: RunSummary, nowMs: number): boolean {
  return run.state.state === 'running' && nowMs - (run.last_output_ms ?? run.started_ms) >= QUIET_MS
}

export function runWorks(run: RunSummary, items: readonly QueueItem[], nowMs: number): boolean {
  return run.state.state === 'running' && !isQuiet(run, nowMs) && !items.some((item) => item.run === run.id)
}

export const NONE_WORKING: ReadonlySet<string> = new Set()

/** The keys of the board's tasks that a run works on, for the cards of the Tasks page. */
export function workingTasks(
  board: string | null,
  runs: readonly RunSummary[],
  items: readonly QueueItem[],
  nowMs: number,
): ReadonlySet<string> {
  const own = runs.filter((run) => board !== null && run.board === board && runWorks(run, items, nowMs))
  return own.length === 0 ? NONE_WORKING : new Set(own.flatMap((run) => run.tasks.map((task) => task.key)))
}

export const WorkingContext = createContext<ReadonlySet<string>>(NONE_WORKING)

/** Puts every moving border at the same place of its turn, whenever each began. */
export function keepBordersInTime(page: Document): () => void {
  const began = (event: AnimationEvent) => {
    if (event.animationName !== 'orbit' || !(event.target instanceof Element)) return
    for (const each of event.target.getAnimations({ subtree: true })) {
      if (each instanceof CSSAnimation && each.animationName === 'orbit') each.startTime = 0
    }
  }
  page.addEventListener('animationstart', began)
  return () => page.removeEventListener('animationstart', began)
}
