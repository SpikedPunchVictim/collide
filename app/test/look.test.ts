import { execFileSync } from 'node:child_process'
import {
  chmodSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  realpathSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import { afterEach, beforeEach, describe, expect, test } from 'vitest'
import { RECORDINGS, keysNamedBy } from '../browser/support/ask-recordings.ts'
import { parseStartLines, writeLoginShell } from '../browser/support/bridge-host.ts'
import { FakeOwner } from '../src/owner/fake.ts'
import { createAsk } from '../src/ask/controller.ts'
import { answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import { LARDER_TASKS } from './support/larder.ts'
import {
  ASK_ID_MAX_BYTES,
  DEFAULT_BUDGET,
  MARKER,
  MAX_SOCKET_PATH_BYTES,
  assertLookRoot,
  checkRootLength,
  findOnPath,
  longestSocketPath,
  parseArgs,
  settingsText,
  writeSettings,
} from '../../scripts/look-lib.ts'

// The plain parts of `pnpm look` (ts-0224-tj): the length check, the settings file, the arguments, the marker that
// `look stop` needs, the bridge's start lines and the recordings. Nothing here starts a process or runs `claude`. A
// test that writes a file does it below a temp folder of its own, and the person's `HOME` is a temp folder too.

const SOURCE = join(import.meta.dirname, '..', '..')
const read = (...path: string[]) => readFileSync(join(SOURCE, ...path), 'utf8')

let scratch = ''
beforeEach(() => {
  // The real path: macOS's temp folder is behind a link, and a look's root is always its own real path.
  scratch = realpathSync(mkdtempSync(join(tmpdir(), 'look-test-')))
})
afterEach(() => {
  rmSync(scratch, { recursive: true, force: true })
})

/** The value of `pub const <name>: <type> = <value>;` in a Rust source. */
function constant(source: string, name: string): string {
  const found = new RegExp(`pub const ${name}: [^=]+= ([^;]+);`).exec(source)
  if (found === null) throw new Error(`no \`pub const ${name}\` in the Rust source`)
  return found[1]!.replace(/^"|"$/g, '')
}

describe('the length check', () => {
  test('the limit is the Rust host constant', () => {
    expect(MAX_SOCKET_PATH_BYTES).toBe(Number(constant(read('host/src/daemon.rs'), 'MAX_SOCKET_PATH_BYTES')))
  })

  test('the names in an ask socket path are the ones the host uses', () => {
    const names = longestSocketPath('/r').split('/').slice(-3)
    expect(names).toEqual([
      constant(read('host/src/ask_runner.rs'), 'PHASE_NAME'),
      constant(read('host/src/shim.rs'), 'SOCKET_DIR'),
      constant(read('host/src/shim.rs'), 'SOCKET'),
    ])
  })

  test('the margin covers an ask id the window makes', async () => {
    const owner = new FakeOwner()
    const entry = (key: string, value: unknown) => ({ key, layer: 'default' as const, secret: false, value })
    owner.handle('config.get', (params) =>
      params.key === 'ask.agent'
        ? { entries: [entry('ask.agent', 'claude-haiku')] }
        : { entries: [entry('agents.claude-haiku.kind', 'claude-code'), entry('agents.claude-haiku.model', 'haiku')] },
    )
    owner.handle('ask.start', () => ({}))
    const ask = createAsk({ owner, board: () => 'b-larder' })
    await ask.start('anything')
    const sent = owner.calls.find((call) => call.method === 'ask.start')!.params as { ask: string }
    // `ask-<ms in base 36, 8 characters>-<counter>`: the check assumes this shape and leaves room for the counter.
    expect(sent.ask).toMatch(/^ask-[0-9a-z]{8}-\d+$/)
    expect(sent.ask.length).toBeLessThan(ASK_ID_MAX_BYTES)
    const counter = ASK_ID_MAX_BYTES - 'ask-xxxxxxxx-'.length
    expect(counter).toBeGreaterThanOrEqual(4)
  })

  test('the longest path is the shim socket of an ask, with the longest id the margin allows', () => {
    const path = longestSocketPath('/private/tmp/look.AbCdEf')
    expect(path.startsWith('/private/tmp/look.AbCdEf/data/runs/ask-')).toBe(true)
    expect(path.endsWith('/ask/shim/s')).toBe(true)
    const id = path.slice('/private/tmp/look.AbCdEf/data/runs/'.length, -'/ask/shim/s'.length)
    expect(id.length).toBe(ASK_ID_MAX_BYTES)
  })

  test('a root that leaves the whole path within the limit is accepted', () => {
    expect(() => checkRootLength('/private/tmp/look.AbCdEf')).not.toThrow()
  })

  test('a root that makes the path exactly the limit is accepted and one byte more is refused', () => {
    const fits = '/' + 'a'.repeat(MAX_SOCKET_PATH_BYTES - longestSocketPath('/').length)
    expect(longestSocketPath(fits).length).toBe(MAX_SOCKET_PATH_BYTES)
    expect(() => checkRootLength(fits)).not.toThrow()
    expect(() => checkRootLength(`${fits}a`)).toThrow()
  })

  test('the refusal names the path, its length and the limit', () => {
    const root = `/${'a'.repeat(60)}/look.AbCdEf`
    const path = longestSocketPath(root)
    expect(() => checkRootLength(root)).toThrow(
      new RegExp(`${path}.*${path.length} bytes.*${MAX_SOCKET_PATH_BYTES}`.replaceAll('/', '\\/')),
    )
  })
})

describe('the settings file', () => {
  const FILE = (root: string) => join(root, '.config', 'collide', 'config.yaml')

  test('--agent real writes the Claude entry with the budget and the person HOME and USER for the login', () => {
    const home = join(scratch, 'person')
    writeSettings(scratch, { agent: 'real', budget: DEFAULT_BUDGET }, { HOME: home, USER: 'someone' })
    expect(readFileSync(FILE(scratch), 'utf8')).toBe(
      [
        'ask:',
        '  agent: claude-haiku',
        'agents:',
        '  claude-haiku:',
        '    budget_usd: 0.05',
        '    env:',
        `      HOME: ${JSON.stringify(home)}`,
        '      USER: "someone"',
        '',
      ].join('\n'),
    )
  })

  test('the budget is the one given', () => {
    writeSettings(scratch, { agent: 'real', budget: 0.2 }, { HOME: scratch, USER: 'someone' })
    expect(readFileSync(FILE(scratch), 'utf8')).toContain('    budget_usd: 0.2\n')
  })

  test('the file holds no comment, which the daemon would refuse', () => {
    expect(settingsText(DEFAULT_BUDGET, '/home/someone', 'someone')).not.toContain('#')
  })

  // `pnpm look` does not run on Windows yet (`docs/windows.md`).
  test.skipIf(process.platform === 'win32')('the file is readable by its owner only', () => {
    writeSettings(scratch, { agent: 'real', budget: DEFAULT_BUDGET }, { HOME: scratch, USER: 'someone' })
    expect(statSync(FILE(scratch)).mode & 0o777).toBe(0o600)
  })

  test('a HOME with a quote or a backslash stays one string', () => {
    expect(settingsText(DEFAULT_BUDGET, '/odd "name"\\x', 'someone')).toContain('HOME: "/odd \\"name\\"\\\\x"')
  })

  test('--agent fake writes no settings file', () => {
    expect(writeSettings(scratch, { agent: 'fake', budget: DEFAULT_BUDGET }, { HOME: scratch })).toBe(false)
    expect(readdirSync(scratch)).toEqual([])
  })

  test('--agent real without an absolute HOME is refused and writes nothing', () => {
    expect(() => writeSettings(scratch, { agent: 'real', budget: DEFAULT_BUDGET }, {})).toThrow(/HOME/)
    const relative = { HOME: 'relative' }
    expect(() => writeSettings(scratch, { agent: 'real', budget: DEFAULT_BUDGET }, relative)).toThrow(/HOME/)
    expect(readdirSync(scratch)).toEqual([])
  })

  // `claude` finds its login in the login keychain by the person's USER: with HOME alone it says "Not logged in".
  test('--agent real without a USER is refused and writes nothing', () => {
    const noUser = { HOME: scratch }
    expect(() => writeSettings(scratch, { agent: 'real', budget: DEFAULT_BUDGET }, noUser)).toThrow(/USER/)
    const emptyUser = { HOME: scratch, USER: '' }
    expect(() => writeSettings(scratch, { agent: 'real', budget: DEFAULT_BUDGET }, emptyUser)).toThrow(/USER/)
    expect(readdirSync(scratch)).toEqual([])
  })
})

describe('the arguments', () => {
  test('start with nothing else is a fake agent, the lens recording, under /tmp', () => {
    expect(parseArgs(['start'])).toEqual({
      command: 'start',
      agent: 'fake',
      recording: 'lens',
      budget: DEFAULT_BUDGET,
      base: '/tmp',
      page: null,
      app: false,
    })
  })

  test('start takes the agent, the budget, the base and the page', () => {
    expect(parseArgs(['start', '--agent', 'real', '--budget', '0.1', '--base', '/tmp/x', '--page', '/tmp/p'])).toEqual({
      command: 'start',
      agent: 'real',
      recording: 'lens',
      budget: 0.1,
      base: '/tmp/x',
      page: '/tmp/p',
      app: false,
    })
  })

  test('start takes the name of a recording', () => {
    expect(parseArgs(['start', '--recording', 'filter'])).toMatchObject({ recording: 'filter' })
  })

  test.each([['0'], ['-1'], ['abc'], ['Infinity'], ['']])('a budget of %j is refused', (budget) => {
    expect(() => parseArgs(['start', '--agent', 'real', '--budget', budget])).toThrow(/budget/)
  })

  test('an unknown recording is refused with the names there are', () => {
    expect(() => parseArgs(['start', '--recording', 'nope'])).toThrow(/lens.*filter/)
  })

  test('an unknown agent is refused', () => {
    expect(() => parseArgs(['start', '--agent', 'other'])).toThrow(/agent/)
  })

  test('a budget needs --agent real, and a recording needs the fake agent', () => {
    expect(() => parseArgs(['start', '--budget', '0.1'])).toThrow(/--agent real/)
    expect(() => parseArgs(['start', '--agent', 'real', '--recording', 'lens'])).toThrow(/fake/)
  })

  test('status and stop take one root', () => {
    expect(parseArgs(['status', '/tmp/look.a'])).toEqual({ command: 'status', root: '/tmp/look.a' })
    expect(parseArgs(['stop', '/tmp/look.a'])).toEqual({ command: 'stop', root: '/tmp/look.a' })
    expect(() => parseArgs(['stop'])).toThrow(/root/)
    expect(() => parseArgs(['stop', '/a', '/b'])).toThrow()
  })

  test('start takes no root, and a command or a flag it does not know is refused', () => {
    expect(() => parseArgs(['start', '/tmp/look.a'])).toThrow()
    expect(() => parseArgs([])).toThrow(/start.*status.*stop/)
    expect(() => parseArgs(['go'])).toThrow(/go/)
    expect(() => parseArgs(['start', '--now'])).toThrow(/--now/)
  })
})

describe('the root that stop removes', () => {
  const marked = () => {
    const root = join(scratch, 'look.AbCdEf')
    mkdirSync(root)
    writeFileSync(join(root, MARKER), 'collide look 1\n')
    return root
  }

  test('a root with the look marker is accepted', () => {
    expect(() => assertLookRoot(marked())).not.toThrow()
  })

  test('a folder without the marker is refused', () => {
    const root = join(scratch, 'look.NoMark')
    mkdirSync(root)
    expect(() => assertLookRoot(root)).toThrow(/marker/)
  })

  test('a marker with other text is refused', () => {
    const root = marked()
    writeFileSync(join(root, MARKER), 'something else\n')
    expect(() => assertLookRoot(root)).toThrow(/marker/)
  })

  test('a marker that is a folder is refused', () => {
    const root = join(scratch, 'look.Folder')
    mkdirSync(join(root, MARKER), { recursive: true })
    expect(() => assertLookRoot(root)).toThrow(/marker/)
  })

  test('a relative path is refused', () => {
    expect(() => assertLookRoot('look.AbCdEf')).toThrow(/absolute/)
  })

  test('a link to a root is refused, so that the link is never followed', () => {
    const link = join(scratch, 'look.Link')
    symlinkSync(marked(), link)
    expect(() => assertLookRoot(link)).toThrow(/real path/)
  })

  test('a path that is not there is refused', () => {
    expect(() => assertLookRoot(join(scratch, 'look.Gone'))).toThrow(/no folder/)
  })
})

describe('the start lines of the bridge', () => {
  test('both lines are read', () => {
    expect(parseStartLines('listening 4001 abcdef\nui-tools 4002\n')).toEqual({
      port: 4001,
      token: 'abcdef',
      uiToolsPort: 4002,
    })
  })

  test('the UI-tools port is null until its line is there', () => {
    expect(parseStartLines('listening 4001 abcdef\n')).toEqual({ port: 4001, token: 'abcdef', uiToolsPort: null })
  })

  test('nothing is read until the bridge listens', () => {
    expect(parseStartLines('')).toBeNull()
    expect(parseStartLines('collide-bridge: something\nui-tools 4002\n')).toBeNull()
  })
})

describe('the claude on the PATH', () => {
  const program = (dir: string, mode: number) => {
    mkdirSync(dir, { recursive: true })
    const file = join(dir, 'claude')
    writeFileSync(file, 'not run\n')
    chmodSync(file, mode)
    return file
  }

  test('the first executable of that name is found, and a missing folder is skipped', () => {
    const first = program(join(scratch, 'a'), 0o755)
    program(join(scratch, 'b'), 0o755)
    expect(findOnPath('claude', [join(scratch, 'none'), '', join(scratch, 'a'), join(scratch, 'b')].join(delimiter))).toBe(
      first,
    )
  })

  // `pnpm look` does not run on Windows yet (`docs/windows.md`).
  test.skipIf(process.platform === 'win32')('a file that is not executable is not found', () => {
    program(join(scratch, 'a'), 0o644)
    expect(findOnPath('claude', join(scratch, 'a'))).toBeNull()
  })
})

describe('the fake login shell', () => {
  // `pnpm look` does not run on Windows yet (`docs/windows.md`).
  test.skipIf(process.platform === 'win32')('hands out the PATH it was given, as one string, and runs the script it is given', () => {
    const path = [join(scratch, "it's here"), '/usr/bin', '/bin']
    const shell = writeLoginShell(scratch, path)
    const printed = execFileSync(shell, ['-l', '-i', '-c', 'echo "$PATH"'], { env: {}, encoding: 'utf8' })
    expect(printed.trim()).toBe(path.join(':'))
  })
})

describe('the recordings', () => {
  const AT = '2026-11-28T10:00:00Z'
  const EPIC = 'ep-001-lr-larder-kitchen-stock-tracker'
  const TASKS = join(SOURCE, 'fixtures', 'larder-board', '.collide', 'planning', 'epics', EPIC, 'tasks')

  test.each(Object.keys(RECORDINGS))('%s names only tasks of the fixture board', (name) => {
    const files = readdirSync(TASKS)
    for (const key of keysNamedBy(RECORDINGS[name]!)) {
      const id = key.slice('plan:'.length)
      expect(files.some((file) => file.startsWith(`${id}-`)), key).toBe(true)
    }
  })

  test('the lens recording groups ten of the twelve tasks and leaves two ungrouped', () => {
    expect(keysNamedBy(RECORDINGS.lens!)).toHaveLength(10)
  })

  // The window refuses a call that names something the board does not have, and then draws no chip: a look over a
  // recording that is refused shows nothing to look at.
  test.each(Object.keys(RECORDINGS))('the window accepts every tool call of %s over the fixture\'s tasks', (name) => {
    const store = createUiStore()
    // The fixture's own items carry no labels (the demo data of the tool tests gives each an area); a label the board
    // does not have is refused.
    const files = readdirSync(TASKS).map((file) => readFileSync(join(TASKS, file), 'utf8'))
    expect(files.every((item) => !/^labels:/m.test(item))).toBe(true)
    const tasks = LARDER_TASKS.map((each) => ({ ...each, labels: [] }))
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(tasks) })
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b-larder\nnull' })
    const steps = RECORDINGS[name]!.trim().split('\n').map((line) => JSON.parse(line) as Record<string, unknown>)
    const calls = steps.flatMap((step) => (step.tools_call === undefined ? [] : [step.tools_call]))
    expect(calls.length).toBeGreaterThan(0)
    for (const params of calls) {
      const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params }
      const ask = () => ({ agent: 'claude', model: 'haiku' })
      const reply = answerToolCall(store, { caller: 'ask-1', message }, { tasks, at: AT, ask })
      expect(reply.isError, reply.content[0]?.text).toBeFalsy()
    }
  })

  test.each(Object.keys(RECORDINGS))('%s waits for the request first and every line is JSON', (name) => {
    const lines = RECORDINGS[name]!.trim().split('\n')
    expect(JSON.parse(lines[0]!)).toEqual({ wait_eof: true })
    for (const line of lines) JSON.parse(line)
  })
})
