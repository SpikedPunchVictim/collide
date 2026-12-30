// The entry of the page the browser tests load over a fake owner (ts-0179-ke): the same `App`, with a `FakeOwner` that
// plays the scripted world named in the fragment of the address (`#world=two-boards`; `test/support/worlds.ts`). There
// is no Tauri, no bridge and no daemon. `#shell=1` makes the page act as the shell's, with the folder picker
// (ts-0191-nv). `window.collideFake` is the test's one view into the fake: the methods called, in order, as the client
// sent them, the views `task.list` was asked for (ts-0187-hb), the links the shell was asked to open (ts-0183-ee), and
// (ts-0182-ad) the way to change a Tasks world and announce it.
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from '../../src/App.tsx'
import { OwnerError } from '../../src/owner/index.ts'
import '../../src/index.css'
import { ChatPage } from './ChatPage.tsx'
import { TasksWorld } from '../../test/support/tasks-world.ts'
import { FirstRunWorld } from '../../test/support/first-run-world.ts'
import { AgentsWorld } from '../../test/support/settings-world.ts'
import { WORLDS } from '../../test/support/worlds.ts'

declare global {
  interface Window {
    collideFake: {
      calls(): string[]
      /** The `view` each `task.list` was asked for, in order: undefined for the whole board (ts-0187-hb). */
      views(): unknown[]
      /** Changes a listed task of a Tasks world, as an edit in a checkout would (nothing is announced). */
      edit(key: string, over: Record<string, unknown>): void
      /** Changes the rules of a view the board lists, as an edit of its file would (nothing is announced). */
      editView(name: string, over: Record<string, unknown>): void
      /** The daemon's event that a task of `source` changed (a Tasks world). */
      announce(source: string, key?: string, event?: 'task.changed' | 'task.removed'): void
      /** Takes a task from the listing of a Tasks world, as deleting its file would (nothing is announced). */
      remove(key: string): void
      /** Sets what `task.changes` answers for a task of a Tasks world (nothing is announced) (ts-0189-fg). */
      setChanges(key: string, changes: unknown): void
      /** The daemon's event for a run of a Tasks world: `run.transition`, or `phase.transition` (ts-0189-fg). */
      announceRun(run: string, event?: 'run.transition' | 'phase.transition'): void
      /** The shell's notice that the daemon's event stream ended (`lost`) or came back (`back`). */
      connection(state: 'lost' | 'back'): void
      /** The links `shell.open_external` was asked to open, in order. The fake opens none (ts-0183-ee). */
      opened(): string[]
      /** What the next `shell.pick_folder` answers: the folder the person chose, or null for a cancel (ts-0191-nv). */
      pickNext(path: string | null): void
      /** An event of the daemon, as the shell's channel carries it: an ask's stream, or a tool call (ts-0203-xn). */
      push(method: string, params: unknown): void
      /** The params of each call to `method`, in order (ts-0194-qp). */
      callsTo(method: string): unknown[]
      /** The files a Share wrote were committed: the board's line now holds them (a first-run world, ts-0194-qp). */
      commit(): void
      /** Makes `ui_tools.rotate` refuse with these words, or answer again with null (an agents world, ts-0211-xg). */
      refuseRotate(words: string | null): void
      /** Lets the first `board.list` answer, when the address holds `hold-boards` (ts-0218-sc). */
      releaseBoards(): void
      /** The run's sandbox asks for a host: a card for it, unless the run holds the host for the role (ts-0254-dc). */
      hostAsk(run: string, host: string): void
      /** Makes every call to `method` fail with these words, or answer again with null (ts-0311-nv). */
      fail(method: string, words: string | null): void
      /** Holds matching calls to `method` until `release(method)` is called (`after: true` executes before holding). */
      hold(method: string, match?: Record<string, unknown>, after?: boolean): void
      /** Number of currently held calls waiting on `method`. */
      heldCount(method: string): number
      /** Releases all held calls to `method` and clears its hold. */
      release(method: string): void
      /** Appends a new phase to a run and announces `phase.transition`, with optional phase-specific output entries. */
      advancePhase(run: string, phase: string, entries?: unknown[]): void
      /** Appends a line to the fake daemon log (ts-0431-nc). */
      appendLog(line: string, opts?: { redacted?: number; omittedLines?: number; omittedBytes?: number; cutLines?: number; partialBytes?: number }): void
    }
  }
}

const name = new URLSearchParams(window.location.hash.slice(1)).get('world') ?? ''
const make = Object.hasOwn(WORLDS, name) ? WORLDS[name] : undefined
if (make === undefined) {
  throw new Error(`no fake world named "${name}"; the worlds are ${Object.keys(WORLDS).join(', ')}`)
}
const world = make()
function tasksWorld(): TasksWorld {
  if (!(world instanceof TasksWorld)) throw new Error(`the world "${name}" is not a Tasks world`)
  return world
}
// The shell's own method is answered here, as the shell answers it, and the call is kept for the test to read.
const opened: string[] = []
world.owner.handle('shell.open_external', ({ url }) => {
  opened.push(url)
  return {}
})
// The shell's folder picker, as the fake answers it: only a page told it is the shell's (`#shell=1`) shows it.
let nextPick: string | null = null
world.owner.handle('shell.pick_folder', () => ({ path: nextPick }))
// The shell's mode, as the fake answers it (ts-0215-gt), and the owner's reset, which moves nothing and names a folder.
world.owner.handle('shell.set_defaults', () => ({}))
let fakeNotifications = {
  enabled: false,
  os_native: true,
  show_task_titles: false,
  events: ['needs_human_input', 'cache_expiring', 'budget_cap_hit', 'ready_to_review', 'run_failed'],
}
world.owner.handle('shell.get_notifications', () => fakeNotifications)
world.owner.handle('shell.set_notifications', (params) => {
  fakeNotifications = {
    enabled: params.enabled,
    os_native: params.os_native,
    show_task_titles: params.show_task_titles,
    events: [...params.events],
  }
  return {}
})
world.owner.handle('config.reset', () => ({
  folder: '/fake/.config/collide/set-aside/2026-11-26-101507',
  moved: ['config.yaml', 'packs.yaml', 'packs.lock'],
}))
// Scriptable daemon log for browser specs (ts-0431-nc).
const fakeLog: {
  lines: string[]
  generation: number
  omittedLines: number
  omittedBytes: number
  cutLines: number
  partialBytes: number
  redacted: number
} = {
  lines: [
    '100 daemon started on pid 42',
    '101 GITHUB_TOKEN=[redacted]',
  ],
  generation: 1,
  omittedLines: 4,
  omittedBytes: 128,
  cutLines: 1,
  partialBytes: 6,
  redacted: 1,
}
world.owner.handle('daemon.log', (params) => {
  const after = params.after
  const maxLines = params.max_lines ?? 200
  if (after === undefined || after === null) {
    const kept = fakeLog.lines.slice(-maxLines)
    const dropped = fakeLog.lines.length - kept.length
    return {
      lines: kept,
      cursor: fakeLog.lines.length,
      generation: fakeLog.generation,
      truncated: fakeLog.omittedLines + dropped > 0 || fakeLog.omittedBytes > 0,
      omitted_lines: fakeLog.omittedLines + dropped,
      omitted_bytes: fakeLog.omittedBytes,
      cut_lines: fakeLog.cutLines,
      partial_bytes: fakeLog.partialBytes,
      redacted: fakeLog.redacted,
      reset: false,
      missing: false,
    }
  }
  const fresh = fakeLog.lines.slice(after)
  return {
    lines: fresh,
    cursor: fakeLog.lines.length,
    generation: fakeLog.generation,
    truncated: false,
    omitted_lines: 0,
    omitted_bytes: 0,
    cut_lines: 0,
    partial_bytes: fakeLog.partialBytes,
    redacted: 0,
    reset: false,
    missing: false,
  }
})
// The methods that fail, each with its words. `fail=<method>` on the fragment fails it from the page's first read.
const failing = new Map<string, string>()
const failsFirst = new URLSearchParams(window.location.hash.slice(1)).get('fail')
if (failsFirst !== null) failing.set(failsFirst, 'the daemon said no')
const held = new Map<string, { match: Record<string, unknown> | undefined; after: boolean; waiters: (() => void)[] }>()
const phaseOutputs = new Map<string, unknown[]>()
const answer = world.owner.rpc.bind(world.owner)
world.owner.rpc = async (method, ...args) => {
  const entry = held.get(method)
  const params = args[0] as Record<string, unknown> | undefined
  const matches =
    entry !== undefined &&
    (entry.match === undefined || Object.entries(entry.match).every(([key, value]) => params?.[key] === value))
  if (matches && !entry.after) {
    await new Promise<void>((resolve) => entry.waiters.push(resolve))
  }
  const words = failing.get(method)
  if (words !== undefined) throw new OwnerError(-32000, words)
  if (method === 'run.output') {
    const outParams = args[0] as { run?: string; phase?: string } | undefined
    const key =
      outParams?.run !== undefined && outParams?.phase !== undefined ? `${outParams.run}\0${outParams.phase}` : null
    const entries = key === null ? undefined : phaseOutputs.get(key)
    if (entries !== undefined) {
      world.owner.calls.push({ method, params: outParams })
      return { entries } as never
    }
  }
  const result = await answer(method, ...args)
  if (matches && entry.after) {
    await new Promise<void>((resolve) => entry.waiters.push(resolve))
  }
  return result
}
// `hold-boards` on the fragment keeps the first read of the boards waiting, so a test sees the window first.
let releaseBoards = () => {}
if (new URLSearchParams(window.location.hash.slice(1)).has('hold-boards')) {
  world.listGate = new Promise<void>((resolve) => {
    releaseBoards = resolve
  })
}
window.collideFake = {
  fail: (method, words) => {
    if (words === null) failing.delete(method)
    else failing.set(method, words)
  },
  hold: (method, match, after = false) => {
    held.set(method, { match, after, waiters: [] })
  },
  heldCount: (method) => held.get(method)?.waiters.length ?? 0,
  release: (method) => {
    const entry = held.get(method)
    if (entry === undefined) return
    held.delete(method)
    for (const waiter of entry.waiters) waiter()
  },
  advancePhase: (run, phase, entries) => {
    const existing = tasksWorld().runs.get(run)
    if (existing === undefined) throw new Error(`no run named "${run}"`)
    if (entries !== undefined) phaseOutputs.set(`${run}\0${phase}`, entries)
    tasksWorld().setRun(run, {
      phases: [
        ...existing.phases,
        { name: phase, kind: 'agent', round: existing.phases.length + 1, instances: [], gate_results: {} },
      ],
    })
    tasksWorld().announceRun(run, 'phase.transition')
  },
  calls: () => world.owner.calls.map((call) => call.method),
  views: () =>
    world.owner.calls
      .filter((call) => call.method === 'task.list')
      .map((call) => (call.params as { view?: unknown } | undefined)?.view),
  edit: (key, over) => tasksWorld().edit(key, over),
  editView: (name, over) => tasksWorld().editView(name, over),
  announce: (source, key, event) => tasksWorld().announce(source, key, event),
  remove: (key) => tasksWorld().remove(key),
  setChanges: (key, changes) => tasksWorld().changes.set(key, changes as never),
  announceRun: (run, event) => tasksWorld().announceRun(run, event),
  connection: (state) => world.owner.push({ method: 'shell.connection', params: { state } }),
  opened: () => [...opened],
  pickNext: (path) => {
    nextPick = path
  },
  push: (method, params) => world.owner.push({ method, params } as never),
  callsTo: (method) => world.callsTo(method),
  commit: () => {
    if (!(world instanceof FirstRunWorld)) throw new Error(`the world "${name}" is not a first-run world`)
    world.commit()
  },
  releaseBoards: () => releaseBoards(),
  hostAsk: (run, host) => world.hostAsk(run, host),
  refuseRotate: (words) => {
    if (!(world instanceof AgentsWorld)) throw new Error(`the world "${name}" is not an agents world`)
    world.refuseRotate = words
  },
  appendLog: (line, opts) => {
    fakeLog.lines.push(line)
    if (opts?.redacted !== undefined) fakeLog.redacted += opts.redacted
    if (opts?.omittedLines !== undefined) fakeLog.omittedLines += opts.omittedLines
    if (opts?.omittedBytes !== undefined) fakeLog.omittedBytes += opts.omittedBytes
    if (opts?.cutLines !== undefined) fakeLog.cutLines += opts.cutLines
    if (opts?.partialBytes !== undefined) fakeLog.partialBytes = opts.partialBytes
  },
}

// `chat=<count>` shows the shared chat alone, with that many messages (ts-0545-ch).
const chat = new URLSearchParams(window.location.hash.slice(1)).get('chat')
createRoot(document.getElementById('root')!).render(
  <StrictMode>
    {chat === null ? (
      <App owner={world.owner} shell={new URLSearchParams(window.location.hash.slice(1)).get('shell') === '1'} />
    ) : (
      <ChatPage count={Number(chat)} />
    )}
  </StrictMode>,
)
