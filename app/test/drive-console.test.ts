import { describe, expect, test } from 'vitest'
import { type ConsoleHost, KEPT_LINES, keepConsole } from '../src/dev/drive/console.ts'

// The console the driver keeps for `drive.console` (ts-0225-sz), over a fake page.

function fakeHost() {
  const written: string[] = []
  const listeners = new Map<string, (event: never) => void>()
  const log = (level: string) => (...args: unknown[]) => void written.push(`${level}:${args.join(' ')}`)
  const host: ConsoleHost = {
    console: { log: log('log'), info: log('info'), warn: log('warn'), error: log('error'), debug: log('debug') },
    addEventListener: (type, listener) => void listeners.set(type, listener),
  }
  const fire = (type: string, event: object) => listeners.get(type)!(event as never)
  return { host, written, fire }
}

describe('keepConsole', () => {
  test('keeps each line with its level, and the console still writes it', () => {
    const { host, written } = fakeHost()
    const take = keepConsole(host)
    host.console.warn('careful', 3)
    host.console.log({ a: 1 })
    expect(take().lines).toEqual(['warn: careful 3', 'log: {"a":1}'])
    expect(written).toEqual(['warn:careful 3', 'log:[object Object]'])
  })

  test('writes an Error as its name and message', () => {
    const { host } = fakeHost()
    const take = keepConsole(host)
    host.console.error(new TypeError('no luck'))
    expect(take().lines).toEqual(['error: TypeError: no luck'])
  })

  test('keeps the last 500 lines and no more', () => {
    const { host } = fakeHost()
    const take = keepConsole(host)
    for (let i = 0; i < KEPT_LINES + 25; i += 1) host.console.log(`line ${i}`)
    const lines = take().lines
    expect(KEPT_LINES).toBe(500)
    expect(lines).toHaveLength(500)
    expect(lines[0]).toBe('log: line 25')
    expect(lines.at(-1)).toBe('log: line 524')
  })

  test('errors and unhandled rejections come once, and the call after them is empty', () => {
    const { host, fire } = fakeHost()
    const take = keepConsole(host)
    fire('error', { message: 'boom', filename: 'app.js', lineno: 7 })
    fire('unhandledrejection', { reason: new Error('lost') })
    expect(take().errors).toEqual(['error: boom (app.js:7)', 'unhandledrejection: Error: lost'])
    expect(take().errors).toEqual([])
  })

  test('the lines stay for the next call: only the errors are since the last', () => {
    const { host } = fakeHost()
    const take = keepConsole(host)
    host.console.info('once')
    take()
    expect(take().lines).toEqual(['info: once'])
  })

  test('a console.error line is a line and not an error of the page', () => {
    const { host } = fakeHost()
    const take = keepConsole(host)
    host.console.error('logged')
    expect(take().errors).toEqual([])
  })
})
