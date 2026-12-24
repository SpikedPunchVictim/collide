// The titles of the listed runs' tasks. A run's summary has its task's title once the board's tasks are loaded; one that
// has none is read here, which is slow, so each is read once and kept.
import { useEffect, useRef, useState } from 'react'
import type { RunSummary } from '../loop/types.ts'
import type { OwnerClient } from '../owner/index.ts'

export function useTitles(owner: OwnerClient, runs: readonly RunSummary[]): (run: RunSummary) => string | null {
  const [titles, setTitles] = useState<Readonly<Record<string, string>>>({})
  const asked = useRef(new Set<string>())
  const keyOf = (run: RunSummary) => (run.board == null || run.tasks[0] == null ? null : `${run.board} ${run.tasks[0].key}`)
  useEffect(() => {
    for (const run of runs) {
      const key = keyOf(run)
      if (key === null || run.tasks[0]!.title != null || asked.current.has(key)) continue
      asked.current.add(key)
      owner.rpc('task.get', { board: run.board!, id: run.tasks[0]!.key }).then(
        ({ task }) => task != null && setTitles((now) => ({ ...now, [key]: task.title })),
        // The row shows the key instead. The next list asks again.
        () => asked.current.delete(key),
      )
    }
  }, [owner, runs])
  return (run) => run.tasks[0]?.title ?? titles[keyOf(run) ?? ''] ?? null
}
