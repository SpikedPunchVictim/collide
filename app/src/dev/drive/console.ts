// The page's console, kept for `drive.console` (ts-0225-sz): the last lines it wrote, and the errors and unhandled
// rejections since the last call. The console's own methods still run: they are wrapped, not replaced.
import type { ConsoleTake } from './driver.ts'

/** How many lines are kept. */
export const KEPT_LINES = 500

const LEVELS = ['log', 'info', 'warn', 'error', 'debug'] as const

/** What the log needs of the page: its console and its error events. A test gives it a fake. */
export interface ConsoleHost {
  console: Record<(typeof LEVELS)[number], (...args: unknown[]) => void>
  addEventListener(type: 'error' | 'unhandledrejection', listener: (event: never) => void): void
}

export function formatArg(arg: unknown): string {
  if (typeof arg === 'string') return arg
  if (arg instanceof Error) return `${arg.name}: ${arg.message}`
  try {
    return JSON.stringify(arg) ?? String(arg)
  } catch {
    return String(arg)
  }
}

/** Starts keeping `host`'s console. The page calls it once. */
export function keepConsole(host: ConsoleHost): () => ConsoleTake {
  const lines: string[] = []
  let errors: string[] = []
  const keep = (list: string[], line: string) => {
    list.push(line)
    if (list.length > KEPT_LINES) list.splice(0, list.length - KEPT_LINES)
  }
  for (const level of LEVELS) {
    const original = host.console[level].bind(host.console)
    host.console[level] = (...args: unknown[]) => {
      keep(lines, `${level}: ${args.map(formatArg).join(' ')}`)
      original(...args)
    }
  }
  host.addEventListener('error', (event: { message?: string; filename?: string; lineno?: number }) => {
    const where = event.filename ? ` (${event.filename}:${event.lineno ?? 0})` : ''
    keep(errors, `error: ${event.message ?? 'unknown'}${where}`)
  })
  host.addEventListener('unhandledrejection', (event: { reason?: unknown }) => {
    keep(errors, `unhandledrejection: ${formatArg(event.reason)}`)
  })
  return () => {
    const take = { lines: [...lines], errors }
    errors = []
    return take
  }
}
