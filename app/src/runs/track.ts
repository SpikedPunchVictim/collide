// A run as a track (0.11, Tracks; ts-0405-fy): its segments in order, setup first, each with its state, round, time and
// spend. It is a plain function of the summary the daemon gave last, so a test drives it with a stream of summaries.
// The daemon keeps no span for setup, so that segment is the time from the run's start to its first phase's.
import type { PhaseSummary } from '../components/types.ts'
import type { RunSummary } from '../loop/types.ts'

export type SegmentStatus = 'pending' | 'running' | 'paused' | 'done' | 'failed' | 'stopped' | 'lost'

export interface Segment {
  /** The phase's name, or `SETUP`. */
  readonly name: string
  readonly setup: boolean
  readonly status: SegmentStatus
  readonly round: number
  /** Null before the segment has started. */
  readonly ms: number | null
  readonly spendUsd: number | null
  /** The agents of a fan-out, each with its own state; empty for a phase of one. */
  readonly agents: readonly { readonly name: string; readonly status: SegmentStatus }[]
  /** The counts of the step's `progress` lines, on the segment the run is on. */
  readonly progress: NonNullable<RunSummary['progress']> | null
}

export const SETUP = 'setup'

const STATUS: Record<PhaseSummary['instances'][number]['state']['state'], SegmentStatus> = {
  pending: 'pending',
  running: 'running',
  paused: 'paused',
  ended: 'done',
  failed: 'failed',
  stopped: 'stopped',
  lost: 'lost',
}

/** The state of a phase from its instances': one that needs a look wins over one at work, and that over one done. */
const RANK: readonly SegmentStatus[] = ['failed', 'lost', 'stopped', 'paused', 'running', 'pending', 'done']

function phaseStatus(statuses: readonly SegmentStatus[]): SegmentStatus {
  // Some done and some not started is a fan-out under way.
  if (statuses.includes('done') && statuses.includes('pending')) {
    const rest = RANK.find((status) => statuses.includes(status))!
    return rest === 'pending' ? 'running' : rest
  }
  return RANK.find((status) => statuses.includes(status)) ?? 'pending'
}

function setupSegment(run: RunSummary, firstStart: number | null, nowMs: number): Segment {
  const state = run.state.state
  const status: SegmentStatus =
    firstStart !== null || state === 'ended' || state === 'integrating'
      ? 'done'
      : state === 'running'
        ? 'running'
        : state
  const end = firstStart ?? run.ended_ms ?? nowMs
  return {
    name: SETUP,
    setup: true,
    status,
    round: 1,
    ms: Math.max(0, end - run.started_ms),
    spendUsd: null,
    agents: [],
    progress: null,
  }
}

export function trackOf(run: RunSummary, nowMs: number): readonly Segment[] {
  // The daemon puts a phase with no start first; on a track it is still to come.
  const phases = [...run.phases].sort((a, b) => (a.started_ms ?? Infinity) - (b.started_ms ?? Infinity))
  const firstStart = phases[0]?.started_ms ?? null
  const segments: Segment[] = phases.map((phase) => {
    const agents = phase.instances.map((i) => ({ name: i.id, status: STATUS[i.state.state] }))
    const end = phase.ended_ms ?? run.ended_ms ?? nowMs
    return {
      name: phase.name,
      setup: false,
      status: phaseStatus(agents.map((a) => a.status)),
      round: phase.round,
      ms: phase.started_ms == null ? null : Math.max(0, end - phase.started_ms),
      spendUsd: phase.spend_usd ?? null,
      agents: agents.length > 1 ? agents : [],
      progress: null,
    }
  })
  // A workflow that names its own setup step draws that one.
  if (!phases.some((p) => p.name === SETUP)) segments.unshift(setupSegment(run, firstStart, nowMs))
  const live = run.state.state === 'running' || run.state.state === 'paused'
  const at = segments.findIndex((s) => s.status === 'running' || s.status === 'paused')
  if (live && run.progress != null && at >= 0) segments[at] = { ...segments[at]!, progress: run.progress }
  return segments
}

export function spendOf(segments: readonly Segment[]): number | null {
  const known = segments.flatMap((s) => (s.spendUsd === null ? [] : [s.spendUsd]))
  return known.length === 0 ? null : known.reduce((a, b) => a + b, 0)
}

const STATUS_WORDS: Record<SegmentStatus, string> = {
  pending: 'Not started',
  running: 'Working',
  paused: 'Waiting',
  done: 'Done',
  failed: 'Failed',
  stopped: 'Stopped',
  lost: 'Lost',
}
export const statusWords = (status: SegmentStatus): string => STATUS_WORDS[status]

export function segmentLabel(name: string, round: number): string {
  return round > 1 ? `${name} · round ${round}` : name
}

export function durationWords(ms: number): string {
  const seconds = Math.floor(ms / 1000)
  if (seconds < 60) return `${seconds} s`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes} min ${seconds % 60} s`
  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`
}
