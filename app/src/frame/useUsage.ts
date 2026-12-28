// Reads `run.usage` for the status bar and its Usage tab (ts-0562-us): again when the runs change, and each minute.
import { useEffect, useState } from 'react'
import type { OwnerClient } from '../owner/client.ts'
import type * as G from '../owner/generated.ts'
import { dayStart } from '../runs/usage.ts'

/** The longest range and the period before it. */
const SINCE_DAYS = 180

export function useUsage(owner: OwnerClient, runs: unknown): G.UsageQueryResultOutput | null {
  const [usage, setUsage] = useState<G.UsageQueryResultOutput | null>(null)
  useEffect(() => {
    let gone = false
    const read = () =>
      void owner
        .rpc('run.usage', { since_ms: dayStart(Date.now(), SINCE_DAYS) })
        .then((result) => {
          if (!gone) setUsage(result)
        })
        // A daemon that cannot answer leaves the figures missing, or as last read.
        .catch(() => {})
    read()
    const timer = setInterval(read, 60_000)
    return () => {
      gone = true
      clearInterval(timer)
    }
  }, [owner, runs])
  return usage
}
