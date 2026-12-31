import { describe, expect, test, vi } from 'vitest'
import { FakeOwner, OwnerError } from '../src/owner/index.ts'
import { base64Of, bytesOf, openTerminal } from '../src/runs/terminal.ts'

// One view of an agent's terminal (ts-0408-gp): what is drawn, in what order, and what is sent.

const b64 = (text: string) => base64Of(new TextEncoder().encode(text))
const text = (data: string) => new TextDecoder().decode(bytesOf(data))

function open() {
  const owner = new FakeOwner()
  const screen = {
    cols: 80,
    rows: 24,
    shown: '',
    write(bytes: Uint8Array) {
      this.shown += new TextDecoder().decode(bytes)
    },
    reset() {
      this.shown = ''
    },
  }
  const typed: string[] = []
  const sizes: string[] = []
  const detached: string[] = []
  const problems: (string | null)[] = []
  const say = (terminal: string, data: string) =>
    owner.push({ method: 'run.terminal_output', params: { terminal, data: b64(data) } })
  let opens = 0
  owner.handle('run.take_over', () => {
    const terminal = `t-${++opens}`
    // The daemon's stream may overtake the answer.
    say(terminal, 'live;')
    say('t-other', 'not mine;')
    return {
      terminal,
      session_id: 's',
      replay: b64('replay;'),
      notice: "This terminal runs outside Collide's whole-process profile.",
    }
  })
  owner.handle('run.terminal_input', async ({ data }) => {
    await Promise.resolve()
    typed.push(text(data))
    return {}
  })
  owner.handle('run.terminal_resize', ({ cols, rows }) => {
    sizes.push(`${cols}x${rows}`)
    return {}
  })
  owner.handle('run.detach', ({ terminal }) => {
    detached.push(terminal)
    return {}
  })
  const notices: (string | null)[] = []
  const view = openTerminal(
    owner,
    { run: 'r', phase: 'p' },
    screen,
    (problem) => problems.push(problem),
    (notice) => notices.push(notice),
  )
  return { owner, screen, typed, sizes, detached, problems, notices, say, view }
}

describe('what is drawn', () => {
  test('the replay comes first, then the output that overtook it, and no other terminal', async () => {
    const { screen, say } = open()
    await vi.waitFor(() => expect(screen.shown).toBe('replay;live;'))
    say('t-1', 'more;')
    say('t-other', 'no;')
    expect(screen.shown).toBe('replay;live;more;')
  })

  test('a connection that comes back opens it again and draws the replay once', async () => {
    const { owner, screen } = open()
    await vi.waitFor(() => expect(screen.shown).not.toBe(''))
    owner.push({ method: 'shell.connection', params: { state: 'lost' } })
    owner.push({ method: 'shell.connection', params: { state: 'back' } })
    await vi.waitFor(() => expect(owner.calls.filter((c) => c.method === 'run.take_over')).toHaveLength(2))
    await vi.waitFor(() => expect(screen.shown).toBe('replay;live;'))
  })

  test("a refusal is said in the daemon's words", async () => {
    const owner = new FakeOwner()
    owner.handle('run.take_over', () => {
      throw new OwnerError(-32000, 'this phase has no terminal')
    })
    const problems: (string | null)[] = []
    const screen = { cols: 80, rows: 24, write: () => {}, reset: () => {} }
    openTerminal(owner, { run: 'r', phase: 'p' }, screen, (problem) => problems.push(problem))
    await vi.waitFor(() => expect(problems).toEqual(['this phase has no terminal']))
  })

  test('the start notice is passed through when present', async () => {
    const { notices } = open()
    await vi.waitFor(() =>
      expect(notices).toEqual(["This terminal runs outside Collide's whole-process profile."]),
    )
  })
})

describe('what is sent', () => {
  test('keys keep their order while a call is under way', async () => {
    const { screen, typed, view } = open()
    await vi.waitFor(() => expect(screen.shown).not.toBe(''))
    for (const key of 'héllo') view.type(key)
    await vi.waitFor(() => expect(typed.join('')).toBe('héllo'))
  })

  test('a size is sent once, and only when it changed', async () => {
    const { screen, sizes, view } = open()
    await vi.waitFor(() => expect(screen.shown).not.toBe(''))
    view.resized()
    screen.cols = 100
    view.resized()
    view.resized()
    expect(sizes).toEqual(['100x24'])
  })

  test('closing detaches and sends nothing after it', async () => {
    const { screen, detached, typed, view, say } = open()
    await vi.waitFor(() => expect(screen.shown).toBe('replay;live;'))
    view.close()
    view.type('late')
    say('t-1', 'late;')
    expect([detached, typed, screen.shown]).toEqual([['t-1'], [], 'replay;live;'])
  })

  test('a view closed before it opened detaches when the answer comes', async () => {
    const { detached, view, owner } = open()
    await vi.waitFor(() => expect(owner.calls.some((c) => c.method === 'run.take_over')).toBe(true))
    view.close()
    await vi.waitFor(() => expect(detached).toEqual(['t-1']))
  })
})
