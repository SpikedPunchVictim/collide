import { appendFileSync } from 'node:fs'
import { rename, rm, writeFile } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'
import type { HookInputOutput, HookResultInput, ReportLineOutput } from './generated/index.ts'

type SpanStart = Extract<ReportLineOutput, { kind: 'span.start' }>
type Metric = Extract<ReportLineOutput, { kind: 'metric' }>
type Progress = Extract<ReportLineOutput, { kind: 'progress' }>

/** `ctx.report`: appends report lines to the file named by `COLLIDE_REPORT` (or `COLLIDE_REPORT_OWN` for primary metrics, 0.5). */
export interface HookReport {
  /** Writes `span.start`, runs `run`, then writes `span.end` with `ok` or `error`. Returns what `run` returns. */
  span<T>(name: string, run: () => T | Promise<T>, attrs?: NonNullable<SpanStart['attrs']>): Promise<T>
  /** Writes a `metric` line. */
  metric(name: Metric['name'], value: Metric['value'], unit?: NonNullable<Metric['unit']>): void
  /** Writes a `progress` line. */
  progress(done: Progress['done'], total?: NonNullable<Progress['total']>): void
}

/**
 * `ctx.ok`, `ctx.fail` and `ctx.refuse` write the result file (`COLLIDE_RESULT`) and return what they wrote, so a
 * handler can end with `return ctx.ok(outputs)`.
 */
export interface HookResultWriter {
  ok(outputs?: NonNullable<HookResultInput['outputs']>): Promise<HookResultInput>
  fail(message: NonNullable<HookResultInput['message']>): Promise<HookResultInput>
  refuse(message: NonNullable<HookResultInput['message']>): Promise<HookResultInput>
}

/**
 * The context a hook handler gets (0.6): a convenience over stdin, the result file and the report file, which
 * are the contract.
 */
export interface HookContext extends HookResultWriter {
  /** The `state` of the hook input: the workspace's and the run's outputs so far, and the point's. */
  readonly state: HookInputOutput['state']
  /** The pack's settings, from the hook input. */
  readonly config: HookInputOutput['config']
  /** The pack's data directory for this board (`COLLIDE_PACK_DATA`, 0.7). */
  readonly dataDir: string
  readonly report: HookReport
}

let spanSeq = 0
let resultSeq = 0

/** Builds `state`, `config` and `dataDir` from the hook input and the environment. */
export function createHookContext(input: HookInputOutput): HookContext {
  const report = once(createReport)
  const result = once(createResultWriter)
  return {
    state: input.state,
    config: input.config,
    get dataDir() {
      return packDataDir()
    },
    report: {
      span: (name, run, attrs) => report().span(name, run, attrs),
      metric: (name, value, unit) => report().metric(name, value, unit),
      progress: (done, total) => report().progress(done, total),
    },
    ok: (outputs) => result().ok(outputs),
    fail: (message) => result().fail(message),
    refuse: (message) => result().refuse(message),
  }
}

/** `COLLIDE_PACK_DATA`, read when `ctx.dataDir` is read, so a hook that never needs it runs without it. */
function packDataDir(): string {
  const dir = process.env.COLLIDE_PACK_DATA
  if (dir === undefined || dir === '') {
    throw new Error('ctx.dataDir needs the COLLIDE_PACK_DATA environment variable, and it is not set')
  }
  return dir
}

function once<T>(make: () => T): () => T {
  let made: T | undefined
  return () => (made ??= make())
}

function nonEmptyEnv(name: string): string | undefined {
  const value = process.env[name]
  return value !== undefined && value !== '' ? value : undefined
}

/**
 * Builds `ctx.report`, over the file named by `COLLIDE_REPORT` (and `COLLIDE_REPORT_OWN` for the hook's own primary
 * report channel, removed from `process.env` immediately so child processes cannot inherit it, R5).
 * Span ids are `<pid>-<counter>` (0.5). Outside Collide (neither env var set), writes are silent no-ops.
 */
export function createReport(): HookReport {
  const ownPath = nonEmptyEnv('COLLIDE_REPORT_OWN')
  if (ownPath !== undefined) {
    // Prevent spawned children from inheriting the hook's private primary metric channel (R5).
    delete process.env.COLLIDE_REPORT_OWN
  }

  const targetPath = () => ownPath ?? nonEmptyEnv('COLLIDE_REPORT')
  const writeLine = (record: Record<string, unknown>) => {
    const file = targetPath()
    if (file === undefined) return
    appendFileSync(file, `${JSON.stringify(record)}\n`, 'utf8')
  }

  return {
    async span<T>(
      name: string,
      run: () => T | Promise<T>,
      attrs?: NonNullable<SpanStart['attrs']>,
    ): Promise<T> {
      const id = `${process.pid}-${++spanSeq}`
      const prevParent = process.env.COLLIDE_REPORT_PARENT
      const start: Record<string, unknown> = {
        v: 1,
        kind: 'span.start',
        t: new Date().toISOString(),
        id,
        name,
      }
      if (prevParent !== undefined && prevParent !== '') start.parent = prevParent
      if (attrs !== undefined) start.attrs = attrs
      writeLine(start)
      process.env.COLLIDE_REPORT_PARENT = id
      let status: 'ok' | 'error' = 'ok'
      try {
        return await run()
      } catch (error) {
        status = 'error'
        throw error
      } finally {
        if (prevParent === undefined) {
          delete process.env.COLLIDE_REPORT_PARENT
        } else {
          process.env.COLLIDE_REPORT_PARENT = prevParent
        }
        writeLine({
          v: 1,
          kind: 'span.end',
          t: new Date().toISOString(),
          id,
          status,
        })
      }
    },

    metric(name, value, unit) {
      const line: Record<string, unknown> = {
        v: 1,
        kind: 'metric',
        t: new Date().toISOString(),
        name,
        value,
      }
      if (unit !== undefined) line.unit = unit
      writeLine(line)
    },

    progress(done, total) {
      const line: Record<string, unknown> = {
        v: 1,
        kind: 'progress',
        t: new Date().toISOString(),
        done,
      }
      if (total !== undefined) line.total = total
      writeLine(line)
    },
  }
}

async function writeResultAtomically(path: string, result: HookResultInput): Promise<HookResultInput> {
  const temp = join(dirname(path), `.${basename(path)}.${process.pid}.${++resultSeq}.tmp`)
  try {
    await writeFile(temp, `${JSON.stringify(result)}\n`, { flag: 'wx' })
    await rename(temp, path)
    return result
  } catch (error) {
    await rm(temp, { force: true })
    throw error
  }
}

/** Builds `ctx.ok`, `ctx.fail` and `ctx.refuse`, atomically writing the file named by `COLLIDE_RESULT`. */
export function createResultWriter(): HookResultWriter {
  const write = async (result: HookResultInput): Promise<HookResultInput> => {
    const path = nonEmptyEnv('COLLIDE_RESULT')
    if (path === undefined) {
      throw new Error('ctx result writer needs the COLLIDE_RESULT environment variable, and it is not set')
    }
    return writeResultAtomically(path, result)
  }

  return {
    ok(outputs) {
      const result: HookResultInput = outputs === undefined ? { status: 'ok' } : { status: 'ok', outputs }
      return write(result)
    },
    fail(message) {
      return write({ status: 'fail', message })
    },
    refuse(message) {
      return write({ status: 'refused', message })
    },
  }
}
