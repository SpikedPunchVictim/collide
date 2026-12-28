// What the status bar knows of this computer (ts-0564-sb), folded from one `daemon.host_sample` answer after another.
import { useEffect, useState } from 'react'
import type { OwnerClient, ResultOf } from '../owner/index.ts'
import {
  type CpuTicks,
  type HistoryPoint,
  type RunMemoryShare,
  cpuPercent,
  pushHistory,
  runCpuPercent,
} from './status-bar.ts'

/** How often the daemon is asked while the window is in front, and while it is not. */
export const FRONT_MS = 5_000
export const BACK_MS = 30_000
/** How often the figures that cost more to read are asked for too. */
export const SLOW_MS = 30_000

export interface RunUsage extends RunMemoryShare {
  readonly workCopy: string | null
  /** `undefined` means a newly started run has not had a slow sample yet; `null` means reading failed. */
  readonly ports: readonly number[] | null | undefined
}

export interface BranchState {
  readonly board: string
  readonly branch: string | null
  readonly unpushed: number | null
}

export interface HostState {
  readonly cpuPercent: number | null
  readonly runsCpuPercent: number | null
  readonly ramUsedBytes: number | null
  readonly ramTotalBytes: number | null
  readonly runsRamBytes: number | null
  readonly freeDiskBytes: number | null
  readonly runs: readonly RunUsage[]
  readonly branches: readonly BranchState[]
  readonly history: readonly HistoryPoint[]
  readonly last: {
    readonly atMs: number
    readonly ticks: CpuTicks | null
    readonly nanos: ReadonlyMap<string, number>
  } | null
}

export const NO_SAMPLE: HostState = {
  cpuPercent: null,
  runsCpuPercent: null,
  ramUsedBytes: null,
  ramTotalBytes: null,
  runsRamBytes: null,
  freeDiskBytes: null,
  runs: [],
  branches: [],
  history: [],
  last: null,
}

/** The sum of the readings, or `null` when any is missing. No runs at all use nothing. */
function sum(values: readonly (number | null)[]): number | null {
  return values.reduce<number | null>((total, each) => (total === null || each === null ? null : total + each), 0)
}

/** `slow` says the answer was asked for the slow figures; without it the ones read before are kept. */
export function readSample(
  state: HostState,
  result: ResultOf<'daemon.host_sample'>,
  atMs: number,
  slow: boolean,
): HostState {
  const ticks =
    result.cpu_busy_ticks == null || result.cpu_total_ticks == null
      ? null
      : { busy: result.cpu_busy_ticks, total: result.cpu_total_ticks }
  const answered = result.runs ?? []
  const runs = answered.map((run) => {
    const prevRun = state.runs.find((each) => each.run === run.run)
    return {
      run: run.run,
      residentBytes: run.resident_bytes,
      cpuPercent: runCpuPercent(
        state.last?.nanos.get(run.run) ?? null,
        run.cpu_nanos,
        atMs - (state.last?.atMs ?? atMs),
        result.cpus ?? null,
      ),
      workCopy: run.work_copy ?? null,
      ports: slow ? (run.ports ?? null) : prevRun?.ports,
    }
  })
  const total = cpuPercent(state.last?.ticks ?? null, ticks)
  // Sum known run CPU% so a brand-new run or exited child does not blank the whole runs share;
  // only return null when runs exist and none produced a reading.
  const knownRunCpu = runs.map((run) => run.cpuPercent).filter((v): v is number => v !== null)
  const runsCpu =
    runs.length === 0 ? 0 : knownRunCpu.length === 0 ? null : knownRunCpu.reduce((a, b) => a + b, 0)
  const ramUsed = result.ram_used_bytes ?? null
  const ramTotal = result.ram_total_bytes ?? null
  const runsRam = sum(runs.map((run) => run.residentBytes))
  const share = (bytes: number | null) => (bytes === null || !ramTotal ? null : (bytes / ramTotal) * 100)
  return {
    cpuPercent: total,
    runsCpuPercent: runsCpu,
    ramUsedBytes: ramUsed,
    ramTotalBytes: ramTotal,
    runsRamBytes: runsRam,
    freeDiskBytes: slow ? (result.free_disk_bytes ?? null) : state.freeDiskBytes,
    runs,
    branches: slow
      ? (result.branches ?? []).map((each) => ({
          board: each.board,
          branch: each.branch ?? null,
          unpushed: each.unpushed ?? null,
        }))
      : state.branches,
    history: pushHistory(state.history, {
      atMs,
      cpu: total,
      runsCpu,
      ram: share(ramUsed),
      runsRam: share(runsRam),
    }),
    last: { atMs, ticks, nanos: new Map(answered.map((run) => [run.run, run.cpu_nanos])) },
  }
}

/** The ports the runs' servers listen on; `null` when any run's could not be read. */
export function openPorts(runs: readonly RunUsage[]): { readonly run: string; readonly port: number }[] | null {
  if (runs.some((run) => run.ports === null)) return null
  return runs.flatMap((run) => (run.ports ?? []).map((port) => ({ run: run.run, port })))
}

/** Asks the daemon for samples, less often while the window is not in front. */
export function useHostSample(owner: OwnerClient): HostState {
  const [state, setState] = useState<HostState>(NO_SAMPLE)
  useEffect(() => {
    let left = false
    let timer: ReturnType<typeof setTimeout> | undefined
    let slowAt = 0
    let readAt = 0
    let reading = false
    const inFront = () => !document.hidden && document.hasFocus()
    const read = () => {
      clearTimeout(timer)
      timer = setTimeout(read, inFront() ? FRONT_MS : BACK_MS)
      if (reading) return
      reading = true
      readAt = Date.now()
      const slow = readAt - slowAt >= SLOW_MS
      if (slow) slowAt = readAt
      owner.rpc('daemon.host_sample', { slow }).then(
        (result) => {
          reading = false
          if (!left) setState((now) => readSample(now, result, Date.now(), slow))
        },
        () => {
          // What could not be read is missing, not what it was.
          reading = false
          if (!left) setState((now) => ({ ...NO_SAMPLE, history: now.history }))
        },
      )
    }
    // Coming to the front reads at once, unless a reading is only just in.
    const onFront = () => {
      if (inFront() && Date.now() - readAt >= FRONT_MS) read()
      else {
        clearTimeout(timer)
        timer = setTimeout(read, inFront() ? FRONT_MS : BACK_MS)
      }
    }
    read()
    window.addEventListener('focus', onFront)
    window.addEventListener('blur', onFront)
    document.addEventListener('visibilitychange', onFront)
    return () => {
      left = true
      clearTimeout(timer)
      window.removeEventListener('focus', onFront)
      window.removeEventListener('blur', onFront)
      document.removeEventListener('visibilitychange', onFront)
    }
  }, [owner])
  return state
}
