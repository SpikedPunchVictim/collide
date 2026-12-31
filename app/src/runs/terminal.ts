// One view of an agent's terminal, without the drawing (0.11, Talking to an agent; ts-0408-gp). The daemon answers
// `run.take_over` with a replay, and the output after it comes as notices, which may arrive before the answer does. Keys
// go one call at a time, so two calls cannot swap them.
import { CONNECTION_EVENT, type ChannelEvent, type OwnerClient, toOwnerError } from '../owner/index.ts'

export interface TerminalScreen {
  readonly cols: number
  readonly rows: number
  write(bytes: Uint8Array): void
  /** Clears it, before a replay is written again. */
  reset(): void
}

export interface TerminalView {
  type(text: string): void
  /** Types `text` now, or as soon as the terminal is taken over. */
  offer(text: string): void
  resized(): void
  close(): void
}

type Output = { terminal: string; data: string }

export function openTerminal(
  owner: OwnerClient,
  target: { run: string; phase: string },
  screen: TerminalScreen,
  onProblem: (problem: string | null) => void,
  onNotice?: (notice: string | null) => void,
): TerminalView {
  let name: string | null = null
  /** Output of terminals this view does not know yet; one of them may be its own. */
  let early: Output[] = []
  let opening = false
  let closed = false
  let stop: (() => void) | null = null
  let typed = ''
  // Words offered before there is a terminal to take them.
  let offered = ''
  let sending = false
  let size = ''

  const fail = (failure: unknown) => {
    if (!closed) onProblem(toOwnerError(failure).message)
  }
  const detach = (terminal: string) => void owner.rpc('run.detach', { terminal }).catch(() => {})

  const attach = async () => {
    if (opening || closed) return
    opening = true
    name = null
    early = []
    size = `${screen.cols}x${screen.rows}`
    try {
      const opened = await owner.rpc('run.take_over', { ...target, cols: screen.cols, rows: screen.rows })
      if (closed) return detach(opened.terminal)
      name = opened.terminal
      screen.reset()
      screen.write(bytesOf(opened.replay))
      for (const output of early) if (output.terminal === name) screen.write(bytesOf(output.data))
      onProblem(null)
      onNotice?.(opened.notice ?? null)
      resized()
      typed += offered
      offered = ''
      void send()
    } catch (failure) {
      fail(failure)
    } finally {
      early = []
      opening = false
    }
  }

  const resized = () => {
    const next = `${screen.cols}x${screen.rows}`
    if (name === null || next === size) return
    size = next
    owner.rpc('run.terminal_resize', { terminal: name, cols: screen.cols, rows: screen.rows }).catch(fail)
  }

  const send = async () => {
    if (sending) return
    sending = true
    try {
      while (typed !== '' && name !== null) {
        const data = base64Of(new TextEncoder().encode(typed))
        typed = ''
        await owner.rpc('run.terminal_input', { terminal: name, data })
      }
    } catch (failure) {
      typed = ''
      fail(failure)
    } finally {
      sending = false
    }
  }

  const hear = (event: ChannelEvent) => {
    if (event.method === 'run.terminal_output') {
      if (event.params.terminal === name) screen.write(bytesOf(event.params.data))
      else if (opening) early.push(event.params)
    } else if (event.method === CONNECTION_EVENT) {
      if (event.params.state === 'back') void attach()
      else name = null
    }
  }

  void owner.subscribe(hear).then((unsubscribe) => {
    if (closed) return unsubscribe()
    stop = unsubscribe
    void attach()
  }, fail)

  return {
    type(text) {
      // Keys typed with no terminal to take them are dropped: sent later, they would land somewhere else.
      if (name === null) return
      typed += text
      void send()
    },
    offer(text) {
      if (name === null) offered += text
      else {
        typed += text
        void send()
      }
    },
    resized,
    close() {
      closed = true
      stop?.()
      if (name !== null) detach(name)
      name = null
    },
  }
}

export function bytesOf(base64: string): Uint8Array {
  return Uint8Array.from(atob(base64), (char) => char.charCodeAt(0))
}

export function base64Of(bytes: Uint8Array): string {
  let text = ''
  for (const byte of bytes) text += String.fromCharCode(byte)
  return btoa(text)
}
