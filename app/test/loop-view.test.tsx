import { type ReactElement, type ReactNode, isValidElement } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { AllowedHosts, HostCard } from '../src/loop/HostCard.tsx'
import { SourceCheckCard } from '../src/loop/SourceCheckCard.tsx'
import { StatusCheckCard, mappingSnippet } from '../src/loop/StatusCheckCard.tsx'
import { RunPages, type RunActions } from './support/run-pages.tsx'
import { queueListState } from '../src/loop/Queue.tsx'
import { type LoopState, initialLoopState } from '../src/loop/index.ts'
import type { FollowUp, RefFinding, RunRecord, UserFlag } from '../src/loop/types.ts'
import { versionChips } from '../src/loop/words.ts'
import {
  board,
  claude,
  confirmationItem,
  diff,
  fileRun,
  hostItem,
  permissionItem,
  reviewItem,
  run,
  runRecord,
  sourceCheckItem,
  statusCheckItem,
  turn,
} from './support/loop-world.ts'

// What the page says in words, drawn with no browser (`renderToString`, as `app-shell.test.tsx` does). Clicks need a
// browser: `ts-0082-fp` drives them. The state is built here and the page is a function of it.

const NOW = 10_000_000
const none = async () => {}
let retried = 0
const actions: RunActions = {
  refreshBoards: async () => {
    retried += 1
  },
  selectRun: none,
  stopRun: none,
  pauseRun: () => Promise.resolve(null),
  resumeRun: () => Promise.resolve(null),
  messageAgent: () => Promise.resolve(null),
  answerText: () => Promise.resolve(null),
  startRun: async () => true,
  allowOnce: none,
  deny: none,
  allowHostForRun: none,
  allowHostForPhase: none,
  denyHost: none,
  revokeHost: none,
  rewind: none,
  accept: none,
  acceptLeavingPrivate: none,
  keepAndAccept: none,
  cancelAccept: () => {},
  keepFollowUp: none,
  dismiss: none,
  retry: none,
  reprompt: none,
  discard: none,
  keep: () => {},
  holdChosen: () => {},
  followsChosen: () => false,
  dismissRefusal: () => {},
  pickFile: none,
  openItem: none,
  setBudget: () => {},
  setGuardMode: () => {},
  setPresence: () => {},
}

function stateOf(over: Partial<LoopState> = {}): LoopState {
  return { ...initialLoopState(), loading: false, ...over }
}

const show = (state: LoopState) => renderToString(<RunPages state={state} actions={actions} nowMs={NOW} />)
const count = (html: string, part: string) => html.split(part).length - 1

const followed = { board: 'b-1', task: 'scratch:1', prompt: 'Fix the typo in the readme', run: 'r-1' }
const withBoard = { boards: [board('b-1', '/work/repo')], boardId: 'b-1' }

describe('the page before there is a run', () => {
  test('with no repository the prompt cannot be sent', () => {
    const html = show(stateOf())
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Start the run<\/button>/)
  })

  test('the prompt box is named', () => {
    expect(show(stateOf(withBoard))).toContain('aria-label="What should the agent do?"')
  })

  test('while it loads, the Queue draws its loading bars once the delay is over, and nothing before', () => {
    const quick = show(stateOf({ loading: true }))
    expect(quick).not.toContain('aria-busy')
    const slow = renderToString(
      <RunPages state={stateOf({ loading: true })} actions={actions} nowMs={NOW} loadingDelayMs={0} />,
    )
    expect(slow).toMatch(/role="status" aria-busy="true"/)
    expect(slow).toContain('Loading the queue')
  })

  test("a load that failed is the Queue's error, in an alert, with its reason and Retry", () => {
    const html = show(stateOf({ problem: 'Could not reach Collide: the daemon is not running' }))
    expect(html).toMatch(/role="alert"/)
    expect(html).toContain('What waits for you could not be read.')
    expect(html).toContain('Could not reach Collide: the daemon is not running')
    expect(html).toMatch(/<button[^>]*>Retry<\/button>/)
    expect(count(html, 'role="alert"')).toBe(2) // The page says it once, and the list of what waits once.
  })

  test('a stream that is down is the error state, and the cards of the last read stay, as of its time', () => {
    const at = new Date(2026, 11, 20, 10, 12).getTime()
    const html = show(stateOf({ connection: 'lost', readAt: at, items: [permissionItem('q-1', 'r-1', 'scratch:1')] }))
    expect(html).toContain('What waits for you could not be read.')
    expect(html).toContain('The daemon did not answer. Nothing was changed, and the last cards stay below.')
    expect(html).toContain('As of 10:12')
    expect(html).not.toContain('Lost contact with Collide')
  })

})

describe('the run, named in words', () => {
  const running = stateOf({ ...withBoard, followed, run: run('r-1', 'scratch:1') })

  test('shows the prompt, the state and the step in words', () => {
    const html = show(running)
    expect(html).toContain('Fix the typo in the readme')
    expect(html).toContain('Working')
    expect(html).toContain('The agent is working')
  })

  test('says a finished run is finished and a failed one failed', () => {
    const ended = run('r-1', 'scratch:1', { state: { state: 'ended', outcome: 'done' } })
    expect(show({ ...running, run: ended })).toContain('Finished: done')
    expect(show({ ...running, run: run('r-1', 'scratch:1', { state: { state: 'failed' } }) })).toContain('Failed')
    expect(show({ ...running, run: run('r-1', 'scratch:1', { state: { state: 'stopped' } }) })).toContain('Stopped')
  })

  test('says a run that waits for an answer is waiting for it', () => {
    const html = show({ ...running, run: run('r-1', 'scratch:1', { state: { state: 'paused', cause: 'ask_human' } }) })
    expect(html).toContain('Waiting for your answer')
  })

  test('keeps the engineer\'s detail behind a disclosure', () => {
    const html = show(running)
    const disclosure = html.indexOf('<details')
    expect(disclosure).toBeGreaterThan(-1)
    // The run's id, its branch and folder, and the session id are all after the disclosure opens, and none before.
    for (const detail of ['r-1</', '/tmp/work/r-1', 'session-r-1']) {
      const at = html.indexOf(detail)
      expect(at, detail).toBeGreaterThan(disclosure)
    }
  })

  test('a run whose task was not found still shows, with no prompt', () => {
    const html = show({ ...running, followed: { board: null, task: 'scratch:1', prompt: null, run: 'r-1' } })
    expect(html).toContain('Working')
  })
})

describe('the run card\'s details', () => {
  const details = (html: string) => html.slice(html.indexOf('<details'))
  const task = followed
  const forFile = (over: Parameters<typeof fileRun>[1] = {}) =>
    stateOf({
      ...withBoard,
      followed: { board: null, task: null, prompt: null, run: 'r-file' },
      run: fileRun('r-file', over),
    })

  test('a run with a task, a workflow and a line shows each of them', () => {
    const html = details(show(stateOf({ ...withBoard, followed: task, run: run('r-1', 'scratch:1') })))
    expect(html).toContain('>Task<')
    expect(html).toContain('scratch:1')
    expect(html).toContain('>Workflow<')
    expect(html).toContain('collide/quick')
    expect(html).toContain('>Branch the work started from<')
    expect(html).toContain('>main<')
  })

  test('a file run names its task file in the Task row', () => {
    const html = details(show(forFile({ task_file: '/work/repo/follow-up-probe.md' })))
    expect(html).toContain('none: a task file, /work/repo/follow-up-probe.md')
    expect(html).not.toContain('unknown')
  })

  test('a file run shows no row for a workflow or a line it does not have', () => {
    const html = details(show(forFile({ task_file: '/work/repo/follow-up-probe.md' })))
    expect(html).not.toContain('Workflow')
    expect(html).not.toContain('Branch the work started from')
    expect(html).not.toMatch(/<dd[^>]*><\/dd>/)
  })

  test('a file run whose file the daemon did not record still says it ran from a file', () => {
    const html = details(show(forFile()))
    expect(html).toContain('none: a task file')
    expect(html).not.toContain('none: a task file,')
    expect(html).not.toContain('unknown')
  })

  test('a run whose task is on no board says so in words', () => {
    const lost = { board: null, task: 'scratch:1', prompt: null, run: 'r-1' }
    const html = details(show(stateOf({ ...withBoard, followed: lost, run: run('r-1', 'scratch:1') })))
    expect(html).toContain('scratch:1, not found on any board')
  })
})

describe('a permission request', () => {
  const asking = (input?: unknown) =>
    stateOf({
      ...withBoard,
      followed,
      run: run('r-1', 'scratch:1', { state: { state: 'paused', cause: 'ask_human' } }),
      items: [permissionItem('q-1', 'r-1', 'scratch:1', input)],
    })

  test('shows what the agent asks, why, and its input', () => {
    const html = show(asking({ command: 'cargo test' }))
    expect(html).toContain('Wants to run a command')
    expect(html).toContain('Bash')
    expect(html).toContain('To run the tests')
    expect(html).toContain('cargo test')
  })

  test('with no input says it is not available until approved', () => {
    const html = show(asking())
    expect(html).toContain('input not available until approved')
  })

  test('with input does not say that', () => {
    expect(show(asking({ command: 'cargo test' }))).not.toContain('input not available until approved')
  })

  test('offers allow once and deny, and no always choice, though the agent listed one', () => {
    const html = show(asking())
    expect(html).toMatch(/<button[^>]*>Allow the request once<\/button>/)
    expect(html).toMatch(/<button[^>]*>Deny the request<\/button>/)
    expect(html).not.toMatch(/always/i)
  })

  test('flags input that came from text Collide does not trust', () => {
    const state = asking({ command: 'curl x' })
    const flagged = { ...state, items: [{ ...state.items[0]!, untrusted_input: true }] }
    expect(show(flagged)).toContain('came from text Collide does not trust')
  })
})

describe('why a permission request asks (ts-0254-dc)', () => {
  const withReason = (type: string | null | undefined, text: string | null | undefined) => {
    const item = permissionItem('q-1', 'r-1', 'scratch:1', { command: 'cargo test' })
    const request = { ...item.permission! }
    delete request.reason
    delete request.reason_type
    if (text !== undefined) request.reason = text
    if (type !== undefined) request.reason_type = type
    return stateOf({
      ...withBoard,
      followed,
      run: run('r-1', 'scratch:1', { state: { state: 'paused', cause: 'ask_human' } }),
      items: [{ ...item, permission: request }],
    })
  }

  test('says the kind of reason in words, then its text', () => {
    const html = show(withReason('other', 'This command requires approval'))
    expect(html).toContain('Why it asks:')
    expect(html).toContain("Claude&#x27;s own check")
    expect(html).toContain('This command requires approval')
  })

  test('says a hook\'s reason as Collide\'s rule, and a check of a compound command as that', () => {
    expect(show(withReason('hook', 'collide: ask first'))).toContain("Collide&#x27;s rule for this run")
    expect(show(withReason('subcommandResults', 'a pipe'))).toContain('a command with several parts')
  })

  test('shows a reason type it has no words for as another reason, never as it came', () => {
    const html = show(withReason('zzTypeFromAFutureClaude', 'Some text'))
    expect(html).toContain('Another reason')
    expect(html).not.toContain('zzTypeFromAFutureClaude')
    expect(html).toContain('Some text')
  })

  test('does not take a type that is a name of every object for one it has words for', () => {
    const html = show(withReason('toString', 'Some text'))
    expect(html).toContain('Another reason')
    expect(html).not.toContain('toString')
  })

  test('shows the text alone when the call gave no type, and the type alone when it gave no text', () => {
    const textOnly = show(withReason(undefined, 'Only text'))
    expect(textOnly).toContain('Only text')
    expect(textOnly).not.toContain('Another reason')
    const typeOnly = show(withReason('other', undefined))
    expect(typeOnly).toContain("Claude&#x27;s own check")
  })

  test('shows no line at all when the call gave no reason, or only blank words', () => {
    expect(show(withReason(undefined, undefined))).not.toContain('Why it asks')
    expect(show(withReason(null, null))).not.toContain('Why it asks')
    expect(show(withReason('', '  '))).not.toContain('Why it asks')
  })
})

/** The elements of a tree that are a `button`'s or `Button`'s, with the name each has and what a click does. */
function buttonsOf(node: ReactNode): { name: string; disabled: boolean; click: () => void }[] {
  if (!isValidElement(node)) return Array.isArray(node) ? node.flatMap(buttonsOf) : []
  const props = (node as ReactElement<Record<string, unknown>>).props
  const own =
    typeof props.onClick === 'function'
      ? [
          {
            name: typeof props['aria-label'] === 'string' ? props['aria-label'] : textOf(props.children as ReactNode),
            disabled: props.disabled === true,
            click: props.onClick as () => void,
          },
        ]
      : []
  return [...own, ...buttonsOf(props.children as ReactNode)]
}

function textOf(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node)
  if (Array.isArray(node)) return node.map(textOf).join('')
  return isValidElement(node) ? textOf((node.props as { children?: ReactNode }).children) : ''
}

describe('the host card (ts-0254-dc)', () => {
  const asking = (item = hostItem('q-1', 'r-1', 'scratch:1', 'registry.example.test')) =>
    stateOf({
      ...withBoard,
      followed,
      run: run('r-1', 'scratch:1', { state: { state: 'paused', cause: 'ask_human' } }),
      items: [item],
    })
  const calls: string[] = []
  const record = (name: string) => async (item: string) => {
    calls.push(`${name} ${item}`)
  }
  const recording = {
    allowHostForRun: record('run'),
    allowHostForPhase: record('phase'),
    denyHost: record('deny'),
  }
  const cardOf = (item = hostItem('q-1', 'r-1', 'scratch:1', 'registry.example.test'), sending = false) =>
    HostCard({ item, sending, actions: recording })

  test('names the host, the run, its phase and role, and says it wants to reach the host', () => {
    const html = show(asking())
    expect(html).toContain('Wants to reach a host')
    expect(html).toContain('registry.example.test')
    expect(html).toContain('r-1, build phase')
    expect(html).toContain('collide/builder role')
  })

  test('offers Allow for this run, as the first button, and Deny, and nothing else', () => {
    expect(buttonsOf(cardOf()).map((b) => b.name)).toEqual(['Allow for this run', 'Deny the host'])
  })

  test('says under each button what a yes covers and for how long', () => {
    const html = show(asking())
    expect(html).toContain(
      'registry.example.test, for the collide/builder role, until this run ends. You can revoke it.',
    )
    expect(html).toContain('Claude is told no, and the run goes on.')
    expect(html).not.toContain('Allow once')
    expect(html).not.toContain('Allow for this phase')
  })

  test('says why it asks: the host is not on the board\'s list', () => {
    const html = show(asking())
    expect(html).toContain('Why it asks:')
    expect(html).toContain('This board&#x27;s list of hosts')
    expect(html).toContain('It is not on the list for this board or its pack.')
  })

  test('uses no word of the daemon: no egress, allowlist or event name', () => {
    const html = show(asking())
    expect(html).not.toMatch(/egress|allowlist|network_host|guard\.decision|SandboxNetworkAccess/i)
  })

  test('each button calls its action with the item\'s id, and no other', () => {
    calls.length = 0
    const buttons = buttonsOf(cardOf())
    buttons[0]!.click()
    buttons[1]!.click()
    expect(calls).toEqual(['run q-1', 'deny q-1'])
  })

  test('a git host offers Allow for this phase and Deny, with the warning, and no Allow for this run', () => {
    const item = hostItem('q-2', 'r-1', 'scratch:1', 'github.com', { git: true })
    expect(buttonsOf(cardOf(item)).map((b) => b.name)).toEqual(['Allow for this phase', 'Deny the host'])
    const html = show(asking(item))
    expect(html).toContain('A script in this run could push with your saved sign-in.')
    expect(html).toContain('github.com serves git, so it has no Allow for this run: a yes covers this phase only.')
    expect(html).toContain('github.com, for this build phase only. The next phase asks again.')
    expect(html).not.toMatch(/<button[^>]*>Allow for this run<\/button>/)
  })

  test('which hosts are git hosts is the daemon\'s: the item says so, whatever the name', () => {
    const item = hostItem('q-2', 'r-1', 'scratch:1', 'git.corp.example', { git: true })
    expect(buttonsOf(cardOf(item)).map((b) => b.name)).toEqual(['Allow for this phase', 'Deny the host'])
    const plain = hostItem('q-3', 'r-1', 'scratch:1', 'github.com', { git: false })
    expect(buttonsOf(cardOf(plain)).map((b) => b.name)).toEqual(['Allow for this run', 'Deny the host'])
  })

  test('a git host\'s phase button calls Allow for this phase', () => {
    calls.length = 0
    const item = hostItem('q-2', 'r-1', 'scratch:1', 'github.com', { git: true })
    buttonsOf(cardOf(item))[0]!.click()
    expect(calls).toEqual(['phase q-2'])
  })

  test('the buttons are off while an answer is on its way', () => {
    expect(buttonsOf(cardOf(undefined, true)).map((b) => b.disabled)).toEqual([true, true])
  })

  test('a host item the page cannot read (no host) is listed as one it cannot answer', () => {
    const item = { ...hostItem('q-1', 'r-1', 'scratch:1', 'registry.example.test'), host: null }
    expect(show(asking(item))).toContain('This page cannot answer this one yet.')
  })

  test('a refusal of an answer is a red line in the card it came from, and the card stays with its buttons', () => {
    const html = show({
      ...asking(),
      hostRefusal: {
        item: 'q-1',
        message: 'registry.example.test serves git, so it can be allowed for this phase only.',
      },
    })
    expect(html).toMatch(
      /<div [^>]*role="alert"[^>]*><strong>Collide refused that\.<\/strong> registry\.example\.test serves git/,
    )
    expect(html).toContain('Allow for this run')
    expect(html).toContain('Deny the host')
    // It is in the card, and not also in the page's banner (which has a Dismiss button).
    expect(html.match(/Collide refused that\./g)).toHaveLength(1)
    expect(html).not.toContain('Dismiss')
  })

  test('a refusal of another card is not in this one', () => {
    const html = show({ ...asking(), hostRefusal: { item: 'q-other', message: 'No.' } })
    expect(html).not.toContain('Collide refused that.')
  })
})

describe('the hosts you allowed (ts-0254-dc)', () => {
  const held = [
    { host: 'pypi.org', role: 'collide/builder', since_ms: new Date(2026, 11, 4, 9, 48).getTime() },
    { host: 'static.crates.io', role: 'other/reviewer', since_ms: new Date(2026, 11, 4, 10, 2).getTime() },
  ]
  const live = run('r-1', 'scratch:1', { state: { state: 'running' } })
  const holding = (over: Partial<LoopState> = {}) =>
    stateOf({ ...withBoard, followed, run: live, record: runRecord('r-1', { held_hosts: held }), ...over })

  test('lists one row for each host with its role and since when', () => {
    const html = show(holding())
    expect(html).toContain('Allowed hosts')
    expect(html).toContain('pypi.org')
    expect(html).toContain('static.crates.io')
    expect(html).toContain('collide/builder role')
    expect(html).toContain('other/reviewer role')
    expect(html).toContain('Since')
    expect(html).toContain('09:48')
    expect(html).toContain('10:02')
    expect(html.match(/Revoke pypi\.org/g)).toHaveLength(1)
  })

  test('says what Revoke does: the phase running keeps the host and the next asks again', () => {
    expect(show(holding())).toContain(
      "Revoke: from the run&#x27;s next phase, you are asked again for the host; the phase running now keeps it. " +
        'Every one ends when the run ends.',
    )
  })

  test('lists the hosts of the proxy beside those of the sandbox, once each, with their source', () => {
    const egress = [
      { host: 'crates.io', allowed: true, reason: 'allowed', at_ms: new Date(2026, 11, 4, 11, 5).getTime() },
      { host: 'crates.io', allowed: true, reason: 'allowed', at_ms: new Date(2026, 11, 4, 11, 30).getTime() },
    ]
    const html = show(holding({ record: runRecord('r-1', { held_hosts: held, egress_decisions: egress }) }))
    expect(html.match(/>Allowed hosts</g)).toHaveLength(1)
    expect(html).toContain('Claude’s sandbox')
    expect(html).toContain('Run’s proxy')
    expect(html.match(/>crates\.io</g)).toHaveLength(1)
    expect(html).toContain('11:05')
    expect(html).toContain('Set when the run started; no Revoke')
    expect(html).not.toContain('Revoke crates.io')
    expect(html).not.toContain('Refusals')
  })

  test('lists the refusals of both sources with their rule, count and last time', () => {
    const at = (minute: number) => new Date(2026, 11, 4, 12, minute).getTime()
    const decision = {
      phase: 'work',
      tool_call_id: 'c-1',
      layer: 'hook',
      verdict: 'deny',
      rule: 'sudo',
      scope: 'once',
      actor: 'workflow',
      program: 'env',
      at_ms: at(1),
    } as const
    const decisions: RunRecord['decisions'] = [
      decision,
      { ...decision, tool_call_id: 'c-2', at_ms: at(7) },
      // A Revoke and an allow refuse nothing.
      { ...decision, tool_call_id: '', layer: 'person', scope: 'run', rule: null, host: 'revoked.test' },
      { ...decision, verdict: 'allow', rule: 'allowed-rule' },
    ]
    const egress = [
      { host: 'evil.test', allowed: false, reason: "host 'evil.test' is not listed (rule: run.hosts)", at_ms: at(9) },
    ]
    const html = show(holding({ record: runRecord('r-1', { decisions, egress_decisions: egress }) }))
    expect(html).toMatch(/>sudo<\/td>.*?>env<\/code>.*?>2<\/td><td[^>]*>12:07</)
    expect(html).toMatch(/>run\.hosts<\/td>.*?>evil\.test<\/code>.*?>1<\/td><td[^>]*>12:09</)
    expect(html).not.toContain('revoked.test')
    expect(html).not.toContain('allowed-rule')
  })

  test.each([
    ['person', 'You'],
    ['harness', 'Collide'],
    ['sandbox', 'Claude’s sandbox'],
  ] as const)('names the source of a refusal of the %s layer', (layer, source) => {
    const refused: RunRecord['decisions'][number] = {
      phase: 'work',
      tool_call_id: 'c-1',
      layer,
      verdict: 'deny',
      rule: 'some-rule',
      scope: 'once',
      actor: 'workflow',
      at_ms: new Date(2026, 11, 4, 12, 0).getTime(),
    }
    const html = show(holding({ record: runRecord('r-1', { held_hosts: [], decisions: [refused] }) }))
    expect(html).toContain(`>${source}</td>`)
  })

  test('lists no refusal for a ref change found at the end of a phase', () => {
    const found: RunRecord['decisions'][number] = {
      phase: 'work',
      tool_call_id: '',
      layer: 'harness',
      verdict: 'deny',
      rule: 'moved branch main',
      scope: 'run',
      actor: 'workflow',
      at_ms: new Date(2026, 11, 4, 12, 0).getTime(),
    }
    const only = show(holding({ record: runRecord('r-1', { decisions: [found] }) }))
    expect(only).not.toContain('Refusals')

    const refused = { ...found, tool_call_id: 'c-1', scope: 'once', rule: 'host-not-listed' } as const
    const both = show(holding({ record: runRecord('r-1', { decisions: [found, refused] }) }))
    expect(both).toContain('>host-not-listed</td>')
    expect(both).not.toContain('moved branch main')
  })

  test('shows no list for a run that holds nothing and was refused nothing', () => {
    const html = show(holding({ record: runRecord('r-1') }))
    expect(html).not.toContain('Allowed hosts')
    expect(html).not.toContain('Refusals')
  })

  test('shows no row for a run that ended, whatever a record says', () => {
    const ended = run('r-1', 'scratch:1', { state: { state: 'ended', outcome: 'done' } })
    expect(show(holding({ run: ended }))).not.toContain('pypi.org')
  })

  test('shows no row for a run that was stopped or failed', () => {
    for (const state of [{ state: 'stopped' }, { state: 'failed' }] as const) {
      expect(show(holding({ run: run('r-1', 'scratch:1', { state }) }))).not.toContain('pypi.org')
    }
  })

  test('shows no row without a record', () => {
    expect(show(holding({ record: null }))).not.toContain('Allowed hosts')
  })

  test('Revoke calls the action with the host of its row', () => {
    const revoked: string[] = []
    const tree = AllowedHosts({
      hosts: held,
      sending: false,
      onRevoke: async (host) => {
        revoked.push(host)
      },
    })
    const buttons = buttonsOf(tree)
    expect(buttons.map((b) => b.name)).toEqual(['Revoke pypi.org', 'Revoke static.crates.io'])
    buttons[1]!.click()
    expect(revoked).toEqual(['static.crates.io'])
  })

  test('a refusal of a Revoke is a red line under the table', () => {
    const html = show(holding({ hostRefusal: { item: null, message: 'Run r-1 holds no allow for x.example.test.' } }))
    expect(html).toMatch(
      /<\/table><\/div><div [^>]*role="alert"[^>]*><strong>Collide refused that\.<\/strong> Run r-1 holds/,
    )
    expect(html.match(/Collide refused that\./g)).toHaveLength(1)
    expect(html).not.toContain('Dismiss')
  })

  test('the section stays for a refused Revoke when the daemon reports no rows, and for a run that ended', () => {
    const refused = { hostRefusal: { item: null, message: 'Run r-1 has ended; nothing is held.' } }
    const none = show(holding({ record: runRecord('r-1'), ...refused }))
    expect(none).toContain('Allowed hosts')
    expect(none).toContain('Run r-1 has ended; nothing is held.')
    const ended = run('r-1', 'scratch:1', { state: { state: 'ended', outcome: 'done' } })
    expect(show(holding({ run: ended, ...refused }))).toContain('Run r-1 has ended; nothing is held.')
  })

  test('Revoke is off while an answer is on its way', () => {
    const tree = AllowedHosts({ hosts: held, sending: true, onRevoke: none })
    expect(buttonsOf(tree).map((b) => b.disabled)).toEqual([true, true])
  })
})

describe('the review item', () => {
  const ended = run('r-1', 'scratch:1', { state: { state: 'ended', outcome: 'done' } })
  const reviewing = (over: Partial<LoopState> = {}) =>
    stateOf({
      ...withBoard,
      followed,
      run: ended,
      items: [reviewItem('q-review', 'r-1', 'scratch:1')],
      diff: diff([
        { path: 'src/a.ts', status: 'modified', additions: 3, deletions: 1 },
        { path: 'logo.png', status: 'added' },
      ]),
      ...over,
    })

  test('says it is ready to review, and lists the changed files with their counts in words', () => {
    const html = show(reviewing())
    expect(html).toContain('Ready to review')
    expect(html).toContain('src/a.ts')
    expect(html).toContain('3 added, 1 removed')
    expect(html).toContain('logo.png')
    expect(html).toContain('binary file')
  })

  test('has the three answers, each named', () => {
    const html = show(reviewing())
    expect(html).toMatch(/<button[^>]*>Accept the run<\/button>/)
    expect(html).toMatch(/<button[^>]*>Send back<\/button>/)
    expect(html).toMatch(/<button[^>]*>Discard the run<\/button>/)
    expect(html).toContain('aria-label="What should change?"')
  })

  test('shows the patch of the picked file as lines: its file line, hunk, added, removed and kept lines', () => {
    const text = 'diff --git a/src/a.ts b/src/a.ts\n@@ -1,2 +1,2 @@\n keep\n-old\n+new\n'
    const html = show(reviewing({ picked: 'src/a.ts', patch: { path: 'src/a.ts', text, bytes: 60, truncated: false } }))
    const kinds = [...html.matchAll(/data-kind="(\w+)"/g)].map((each) => each[1])
    expect(kinds).toEqual(['meta', 'hunk', 'ctx', 'del', 'add'])
    expect(html).toMatch(/data-kind="add"[^>]*data-line="2"/)
    expect(html).not.toContain('<pre')
  })

  test('says a patch that was cut was cut', () => {
    const html = show(
      reviewing({
        picked: 'src/a.ts',
        patch: { path: 'src/a.ts', text: '@@', bytes: 99_000, truncated: true },
      }),
    )
    expect(html).toContain('cut short')
  })

  test('counts the files left out of the list', () => {
    const state = reviewing()
    const more = { ...state, diff: { ...state.diff!, more: 4 } }
    expect(show(more)).toContain('4 more files')
  })

  test('after one press of discard it says what is deleted, and offers to keep it', () => {
    const html = show(reviewing({ confirmingDiscard: true }))
    expect(html).toContain('Delete this work?')
    expect(html).toContain('copy of the project')
    expect(html).toContain('2 changed files')
    expect(html).toContain('Your own checkout is not touched')
    expect(html).toMatch(/<button[^>]*>Yes, delete this work<\/button>/)
    expect(html).toMatch(/<button[^>]*>Keep the work<\/button>/)
  })

  test('the question about discarding names the run it is about, not another run in the Queue', () => {
    const other = run('r-2', 'scratch:2', { state: { state: 'ended', outcome: 'done' } })
    const html = show(
      reviewing({
        confirmingDiscard: true,
        run: other,
        items: [reviewItem('q-other', 'r-2', 'scratch:2'), reviewItem('q-review', 'r-1', 'scratch:1')],
      }),
    )
    expect(html).toMatch(/Delete this work[\s\S]*Run r-2/)
    expect(html).not.toMatch(/Run r-1/)
  })

  test('a review whose changes could not be read says so, and does not count them as none', () => {
    const html = show(reviewing({ confirmingDiscard: true, diff: null, diffProblem: 'the run\'s branch is gone' }))
    expect(html).toContain('could not read what changed: the run&#x27;s branch is gone')
    expect(html).not.toContain('0 changed files')
    expect(html).toMatch(/<button[^>]*>Yes, delete this work<\/button>/)
  })

  describe('the line for a branch the run moved (ts-0263-rd)', () => {
    const moved: RefFinding = {
      change: 'moved',
      name: 'refs/heads/main',
      before: '3f2a91c0d4e5b6a7',
      after: '8d04e7b1c2d3e4f5',
      checked_out: true,
    }
    const withFindings = (findings: RefFinding[]) =>
      reviewing({ record: runRecord('r-1', { state: ended.state, ref_findings: findings }) })

    test('shows the sentence under the changed files, with the name as code', () => {
      const html = show(withFindings([moved]))
      expect(html).toContain('<code class="font-mono">main</code>')
      expect(html).toContain('moved while this run worked, and Collide did not move it.')
      expect(html).toContain('<code class="font-mono">3f2a91c</code>')
      expect(html.indexOf('Changed files')).toBeLessThan(html.indexOf('and Collide did not move it.'))
    })

    test("comes before a picked file's patch, so a long patch does not push it down", () => {
      const text = 'diff --git a/src/a.ts b/src/a.ts\n@@ -1 +1 @@\n-old\n+new\n'
      const html = show(
        reviewing({
          record: runRecord('r-1', { state: ended.state, ref_findings: [moved] }),
          picked: 'src/a.ts',
          patch: { path: 'src/a.ts', text, bytes: 40, truncated: false },
        }),
      )
      expect(html.indexOf('and Collide did not move it.')).toBeGreaterThan(0)
      expect(html.indexOf('and Collide did not move it.')).toBeLessThan(html.indexOf('data-kind="hunk"'))
    })

    test('shows when what changed could not be read', () => {
      const html = show(
        reviewing({
          record: runRecord('r-1', { state: ended.state, ref_findings: [moved] }),
          diff: null,
          diffProblem: 'git failed',
        }),
      )
      expect(html).toContain('Collide could not read what changed')
      expect(html).toContain('and Collide did not move it.')
    })

    test('keeps Accept, Send back and Discard, and says the flag stays on the record', () => {
      const html = show(withFindings([moved]))
      expect(html).toMatch(/<button[^>]*>Accept the run<\/button>/)
      expect(html).toMatch(/<button[^>]*>Send back<\/button>/)
      expect(html).toMatch(/<button[^>]*>Discard the run<\/button>/)
      expect(html).toContain('Still yours. The flag stays on the run&#x27;s record.')
    })

    test('shows a name with markup in it as text', () => {
      const created: RefFinding = {
        change: 'created',
        name: 'refs/heads/<img src=x>',
        after: 'abc',
        checked_out: false,
      }
      const html = show(withFindings([created]))
      expect(html).toContain('&lt;img src=x&gt;')
      expect(html).not.toContain('<img src=x>')
    })

    test('shows one line for each finding', () => {
      const html = show(withFindings([moved, { change: 'more', count: 2 }]))
      expect(html).toContain('2 more branches and tags changed.')
      expect(html).toContain('and Collide did not move it.')
    })

    test('shows nothing for a record with no findings, an empty list, or no record', () => {
      for (const state of [
        reviewing({ record: runRecord('r-1') }),
        withFindings([]),
        reviewing({ record: null }),
      ]) {
        const html = show(state)
        expect(html).not.toContain('Collide did not')
        expect(html).not.toContain('Still yours')
      }
    })
  })

  test('a refusal has a button that dismisses it', () => {
    const html = show(reviewing({ refusal: 'Git could not read the branch.' }))
    expect(html).toMatch(
      /role="alert"[^>]*><span[^>]*>Git could not read the branch\.<\/span><button[^>]*>Dismiss the message<\/button>/,
    )
  })

  test('with no confirmation asked the first discard button is plain', () => {
    expect(show(reviewing())).not.toContain('Yes, delete this work')
  })

  test('a refused answer shows its reason in an alert, and the item and its buttons stay', () => {
    const html = show(reviewing({ refusal: 'Your checkout is on `dev`. Switch to `main`, then accept again.' }))
    expect(html).toMatch(/role="alert"[^>]*><span[^>]*>Your checkout is on/)
    expect(html).toMatch(/<button[^>]*>Accept the run<\/button>/)
  })

  test('says what an answer did', () => {
    const html = show(stateOf({ ...withBoard, notice: 'Accepted. The work is merged into your checkout.' }))
    expect(html).toMatch(/role="status"[^>]*>[^<]*Accepted\. The work is merged/)
  })

  test('buttons are off while an answer is on its way', () => {
    const html = show(reviewing({ sending: true }))
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Accept the run<\/button>/)
  })

  test('another item of the Queue is listed, and one with a run can be opened', () => {
    const html = show(
      reviewing({
        items: [reviewItem('q-review', 'r-1', 'scratch:1'), reviewItem('q-other', 'r-2', 'scratch:2')],
      }),
    )
    expect(html).toContain('Also waiting')
    expect(html).toMatch(/<button[^>]*>Open the run<\/button>/)
  })

  test('a request of another run is answered in the list, with what it would use in full', () => {
    const asked = permissionItem('q-p', 'r-2', 'scratch:2', { command: 'cargo test --workspace' })
    const items = [reviewItem('q-review', 'r-1', 'scratch:1'), asked]
    const html = show(reviewing({ items }))
    expect(html).toContain('cargo test --workspace')
    expect(html).toContain('scratch:2 · r-2')
    expect(html).toMatch(/<button[^>]*>Allow the request once<\/button>/)
    expect(html).toMatch(/<button[^>]*>Deny the request<\/button>/)
    expect(html).toMatch(/<button[^>]*>Open the run<\/button>/)
    expect(show(reviewing({ items, sending: true, answering: 'q-p' }))).toContain('Sending your answer…')
  })

  test('words about a listed card are said at the card, and in the banner once it has left', () => {
    const asked = permissionItem('q-p', 'r-2', 'scratch:2')
    const words = { refusal: 'The agent is gone.', refusalItem: 'q-p' }
    const at = show(reviewing({ items: [reviewItem('q-review', 'r-1', 'scratch:1'), asked], ...words }))
    expect(count(at, 'The agent is gone.')).toBe(1)
    expect(at.indexOf('The agent is gone.')).toBeGreaterThan(at.indexOf('Deny the request'))
    expect(count(show(reviewing(words)), 'The agent is gone.')).toBe(1)
  })

  test('opening a run is said at once', () => {
    const items = [reviewItem('q-1', 'r-2', 'scratch:2')]
    expect(show(stateOf({ ...withBoard, items, opening: 'q-1' }))).toMatch(/<button[^>]*disabled[^>]*>Opening the run…/)
  })

  test('an item the page cannot answer says so and offers no answer', () => {
    const resumable = reviewItem('q-c', 'r-1', 'scratch:1', ['resume'])
    const conflict = { ...resumable, kind: 'conflict' as const, title: 'A conflict' }
    const html = show(reviewing({ items: [conflict] }))
    expect(html).toContain('A conflict')
    expect(html).toContain('This page cannot answer this one yet')
    expect(html).not.toMatch(/<button[^>]*>Accept the run<\/button>/)
  })
})

describe('a confirmation the CLI asked for', () => {
  const asked = confirmationItem('confirm-1', 'plan:pr-0003-km')

  test('is listed with its own title, the words for its kind, and an Accept and a Dismiss', () => {
    const html = show(stateOf({ ...withBoard, items: [asked] }))
    expect(html).toContain('Also waiting')
    expect(html).toContain('Confirm: accept proposal plan:pr-0003-km')
    expect(html).toContain('Needs your confirmation')
    expect(html).toMatch(/<button[^>]*>Accept the request<\/button>/)
    expect(html).toMatch(/<button[^>]*>Dismiss the card<\/button>/)
    expect(html).not.toContain('This page cannot answer this one yet')
  })

  test('offers no Open, because it has no run', () => {
    const html = show(stateOf({ ...withBoard, items: [asked] }))
    expect(html).not.toMatch(/<button[^>]*>Open the run<\/button>/)
  })

  test('has its buttons off while an answer is on its way', () => {
    const html = show(stateOf({ ...withBoard, items: [asked], sending: true }))
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Accept the request<\/button>/)
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Dismiss the card<\/button>/)
  })

  test('offers only the answers its item takes', () => {
    const dismissOnly = { ...asked, answers: ['dismiss' as const] }
    const html = show(stateOf({ ...withBoard, items: [dismissOnly] }))
    expect(html).toMatch(/<button[^>]*>Dismiss the card<\/button>/)
    expect(html).not.toMatch(/<button[^>]*>Accept the request<\/button>/)
  })
})

describe('the two version chips', () => {
  test('in range: left off the Overview (shown in Settings > Agents)', () => {
    const html = show(stateOf({ versions: claude() }))
    expect(html).not.toContain('latest 2.1.330')
    expect(html).not.toContain('Outside the tested range')
  })

  test('out of range: still warns where a run is started', () => {
    const html = show(stateOf({ versions: claude({ in_use: '2.2.0', in_tested_range: false }) }))
    expect(html).toContain('Outside the tested range')
  })

  test('with no version in use the Overview shows no out-of-range warning', () => {
    const html = show(stateOf({ versions: claude({ in_use: null, in_tested_range: null, in_use_error: 'not found' }) }))
    expect(html).not.toContain('Outside the tested range')
  })

  test('with no published versions the Overview shows no published chip', () => {
    const html = show(stateOf({ versions: claude({ published: null }) }))
    expect(html).not.toContain('latest ')
    expect(html).not.toContain('Latest published')
  })

  test('with no entry from the daemon there are no chips', () => {
    expect(show(stateOf({ versions: null }))).not.toContain('Claude version in use')
  })
})

describe('what the chips\' tooltips say', () => {
  test('in range: the tested range', () => {
    const chips = versionChips(claude(), NOW)!
    expect(chips.inUse.tooltip).toBe('Tested from 2.1.300 through 2.1.330.')
    expect(chips.inUse.flag).toBeNull()
  })

  test('out of range with a smoke check that passed: the range and when it passed', () => {
    const at = new Date(2026, 10, 14, 9, 0).getTime()
    const chips = versionChips(
      claude({ in_use: '2.2.0', in_tested_range: false, smoke: { passed: true, at_ms: at } }),
      new Date(2026, 11, 1, 12, 0).getTime(),
    )!
    expect(chips.inUse.flag).toBe('Outside the tested range')
    expect(chips.inUse.tooltip).toBe(
      'This version is outside the range Collide has tested. Tested from 2.1.300 through 2.1.330. ' +
        'The smoke check passed 14 Nov.',
    )
  })

  test('out of range with a smoke check that failed: why', () => {
    const at = new Date(2026, 10, 30, 10, 0).getTime()
    const chips = versionChips(
      claude({ in_tested_range: false, smoke: { passed: false, at_ms: at, reason: 'no result event' } }),
      new Date(2026, 11, 1, 12, 0).getTime(),
    )!
    expect(chips.inUse.tooltip).toContain('The smoke check failed Yesterday: no result event.')
  })

  test('out of range with no smoke check yet: says it has not run', () => {
    const chips = versionChips(claude({ in_tested_range: false }), NOW)!
    expect(chips.inUse.tooltip).toContain('The smoke check has not run on this version yet.')
  })

  test('no version in use: the reason the daemon gave', () => {
    const chips = versionChips(claude({ in_use: null, in_tested_range: null, in_use_error: 'not found on PATH' }), NOW)!
    expect(chips.inUse.text).toBe('unknown')
    expect(chips.inUse.tooltip).toContain('not found on PATH')
  })

  test('the published chip shows latest, with stable in its tooltip and the age of the check', () => {
    const published = { latest: '2.1.330', stable: '2.1.311', fetched_ms: NOW - 3 * 3_600_000 }
    const chips = versionChips(claude({ published }), NOW)!
    expect(chips.published?.text).toBe('latest 2.1.330')
    expect(chips.published?.tooltip).toBe('Stable is 2.1.311. Checked 3 h ago.')
  })

  test('a failed fetch shows the last value and says the last check failed', () => {
    const chips = versionChips(
      claude({ published: { latest: '2.1.330', fetched_ms: NOW - 60_000, error: 'timed out' } }),
      NOW,
    )!
    expect(chips.published?.text).toBe('latest 2.1.330')
    expect(chips.published?.tooltip).toBe('Checked 1 min ago. The last check failed: timed out.')
  })

  test('a fetch that never worked says unknown', () => {
    const chips = versionChips(claude({ published: { error: 'offline' } }), NOW)!
    expect(chips.published?.text).toBe('latest unknown')
  })

  test('no published versions hides the published chip', () => {
    expect(versionChips(claude({ published: null }), NOW)!.published).toBeNull()
  })
})

describe('the budget', () => {
  const running = (over: Partial<LoopState> = {}) =>
    stateOf({ ...withBoard, followed, run: run('r-1', 'scratch:1'), ...over })
  const stopped = run('r-1', 'scratch:1', { state: { state: 'stopped' } })
  const reviewing = (over: Partial<LoopState> = {}) =>
    stateOf({
      ...withBoard,
      followed,
      run: run('r-1', 'scratch:1', { state: { state: 'ended', outcome: 'done' } }),
      items: [reviewItem('q-review', 'r-1', 'scratch:1')],
      diff: diff([{ path: 'src/a.ts', status: 'modified', additions: 3, deletions: 1 }]),
      ...over,
    })

  test('the prompt box offers Contained and Ask everything, and says what contained does', () => {
    const html = show(stateOf(withBoard))
    expect(html).toContain('Guard')
    expect(html).toMatch(/<option value="contained" selected="">Contained<\/option>/)
    expect(html).toContain('<option value="ask_everything">Ask everything</option>')
    expect(html).toContain('Commands run inside the sandbox without asking; reaching a new host asks first.')
    expect(html).not.toContain('Your default')
  })

  test('ask everything says every command asks, and the source says whose choice it is', () => {
    const guard = {
      board: 'b-1',
      asked: null,
      facts: { guard_mode: 'ask_everything' as const, source: 'board' as const, presence: 'present' as const },
    }
    const html = show(stateOf({ ...withBoard, guard }))
    expect(html).toMatch(/<option value="ask_everything" selected="">Ask everything<\/option>/)
    expect(html).toContain('Every command and every edit asks first.')
    expect(html).toContain('This board')
  })

  test('an untrusted author says why every command asks', () => {
    const reason = "The task's author is not trusted: every command and every edit asks first."
    const guard = {
      board: 'b-1',
      asked: null,
      facts: {
        guard_mode: 'ask_everything' as const,
        source: 'untrusted_author' as const,
        presence: 'present' as const,
        reason,
      },
    }
    const html = show(stateOf({ ...withBoard, guard }))
    expect(html).toContain('The task&#x27;s author is not trusted: every command and every edit asks first.')
  })

  describe('the flags of the person\'s own Claude settings (ts-0262-jp)', () => {
    const flagsOf = (flags: UserFlag[] | undefined) => ({
      board: 'b-1',
      asked: null,
      facts: {
        guard_mode: 'contained' as const,
        source: 'default' as const,
        presence: 'present' as const,
        ...(flags === undefined ? {} : { flags }),
      },
    })
    const one = (name: string, sentence: string): UserFlag => ({ kind: 'hook', name, sentence })
    const items = (html: string) => {
      const list = /<ul[^>]*aria-labelledby="guard-flags-heading"[^>]*>(.*?)<\/ul>/.exec(html)
      return [...(list?.[1] ?? '').matchAll(/<li[^>]*>(.*?)<\/li>/g)].map((m) => m[1])
    }

    test('the block is headed, and has one line for each flag, in the order given', () => {
      const guard = flagsOf([one('a.sh', 'Your hook `a.sh` first.'), one('b.sh', 'Your hook `b.sh` second.')])
      const html = show(stateOf({ ...withBoard, guard }))
      expect(html).toContain('From your own Claude settings')
      expect(items(html)).toEqual([
        'Your hook <code class="font-mono">a.sh</code> first.',
        'Your hook <code class="font-mono">b.sh</code> second.',
      ])
    })

    test('no block shows for an empty list, or for none', () => {
      expect(show(stateOf({ ...withBoard, guard: flagsOf([]) }))).not.toContain('From your own Claude settings')
      expect(show(stateOf({ ...withBoard, guard: flagsOf(undefined) }))).not.toContain('From your own Claude settings')
      expect(show(stateOf(withBoard))).not.toContain('From your own Claude settings')
    })

    test('a name with markup in it is shown as written, never read as markup', () => {
      const name = '<b>x</b> *y*'
      const html = show(stateOf({ ...withBoard, guard: flagsOf([one(name, `Your hook \`${name}\` runs.`)]) }))
      expect(html).not.toContain('<b>x</b>')
      expect(items(html)).toEqual(['Your hook <code class="font-mono">&lt;b&gt;x&lt;/b&gt; *y*</code> runs.'])
    })

    test('the lines are those of the mode the person chose, not of one read for another', () => {
      const guard = { ...flagsOf([one('a.sh', 'Your hook `a.sh` first.')]), asked: 'contained' as const }
      const html = show(stateOf({ ...withBoard, guard, guardChoice: 'ask_everything' }))
      expect(html).not.toContain('From your own Claude settings')
    })
  })

  test('the prompt box has an unchecked Don\'t wait for me, and says what it does', () => {
    const html = show(stateOf(withBoard))
    expect(html).toMatch(/<input[^>]*type="checkbox"[^>]*\/>\s*Don&#x27;t wait for me/)
    expect(html).not.toMatch(/<input[^>]*type="checkbox"[^>]*checked/)
    expect(html).toContain('Asks are refused and the run goes on.')
  })

  test('Don\'t wait for me is checked when the presence is absent', () => {
    const html = show(stateOf({ ...withBoard, presence: 'absent' }))
    expect(html).toMatch(/<input[^>]*type="checkbox"[^>]*checked/)
  })

  test('the prompt box has a Stop at $ field that starts at 2.50', () => {
    const html = show(stateOf(withBoard))
    expect(html).toContain('Stop at $')
    expect(html).toMatch(/<input[^>]*value="2\.50"/)
  })

  test.each([
    ['', 'Type the most this run may cost, in dollars.'],
    ['0', 'The budget must be above $0.'],
    ['-1', 'The budget must be above $0.'],
    ['abc', '&quot;abc&quot; is not an amount in dollars.'],
  ])('"%s" says why next to the field, and aria marks the field', (budget, why) => {
    const html = show(stateOf({ ...withBoard, budget }))
    expect(html).toContain(why)
    expect(html).toContain('aria-invalid="true"')
  })

  test('a good amount says nothing about the field', () => {
    const html = show(stateOf({ ...withBoard, budget: '1.25' }))
    expect(html).not.toContain('aria-invalid="true"')
    expect(html).not.toContain('The budget must be')
  })

  const WARNING = 'More than $10.00: check the amount.'

  test.each(['10.01', '250'])('%s warns under the field, in muted text, and does not mark the field invalid', (budget) => {
    const html = show(stateOf({ ...withBoard, budget }))
    expect(html).toContain(WARNING)
    expect(html).not.toContain('aria-invalid="true"')
    expect(html).toMatch(/<p id="budget-warning" class="[^"]*text-muted-foreground/)
    expect(html).not.toMatch(/text-destructive[^>]*>More than/)
    expect(html).toMatch(/<input[^>]*aria-describedby="budget-warning"/)
  })

  test.each(['10', '2.50'])('%s shows no warning', (budget) => {
    const html = show(stateOf({ ...withBoard, budget }))
    expect(html).not.toContain('More than $10.00')
    expect(html).not.toContain('budget-warning')
  })

  test('a field that is not an amount shows its problem and no warning', () => {
    const html = show(stateOf({ ...withBoard, budget: 'abc' }))
    expect(html).toContain('is not an amount in dollars.')
    expect(html).not.toContain('More than $10.00')
  })

  test('a review card with 250 in the field warns beside Send back, and Send back stays on', () => {
    const html = show(reviewing({ budget: '250' }))
    expect(html).toContain('The send-back stops at $250.00.')
    expect(html).toContain(WARNING)
    // The words box is empty in a server render, so the button is off for that; the amount adds nothing to it.
    const button = (text: string) => text.match(/<button[^>]*>Send back<\/button>/)![0]
    expect(button(html)).toBe(button(show(reviewing({ budget: '1.25' }))))
  })

  test('a review card with 10 shows no warning', () => {
    expect(show(reviewing({ budget: '10' }))).not.toContain('More than $10.00')
  })

  test('a running run says where it stops, from its record', () => {
    const html = show(running({ record: runRecord('r-1', { budget_usd: 2.5 }) }))
    expect(html).toContain('Stops at $2.50')
  })

  test('a run with no cap in its record says nothing about one', () => {
    expect(show(running({ record: runRecord('r-1') }))).not.toContain('Stops at')
    expect(show(running())).not.toContain('Stops at')
  })

  test('a run that reached its budget says so in words, with the amount', () => {
    const html = show(
      running({ run: stopped, record: runRecord('r-1', { state: { state: 'stopped' }, budget_usd: 2.5, failure: 'budget' }) }),
    )
    expect(html).toContain('Stopped at its budget of $2.50')
    expect(html).not.toContain('Stops at')
  })

  test('a budget stop whose cap is not known still says it', () => {
    const html = show(running({ run: stopped, record: runRecord('r-1', { state: { state: 'stopped' }, failure: 'budget' }) }))
    expect(html).toContain('Stopped at its budget')
    expect(html).not.toContain('budget of')
  })

  test('another failure is not called a budget stop', () => {
    const html = show(running({ run: stopped, record: runRecord('r-1', { state: { state: 'stopped' }, failure: 'no_result' }) }))
    expect(html).not.toContain('Stopped at its budget')
  })

  test('a review card shows the cost of the run from its record', () => {
    const html = show(reviewing({ record: runRecord('r-1', { calls: [turn(0.84)] }) }))
    expect(html).toContain('Cost $0.84')
  })

  test('the cost adds the turns, and a sent-back run shows its own', () => {
    expect(show(reviewing({ record: runRecord('r-1', { calls: [turn(0.5), turn(0.34)] }) }))).toContain('Cost $0.84')
    expect(show(reviewing({ record: runRecord('r-2', { calls: [turn(0.11)] }) }))).toContain('Cost $0.11')
  })

  test('an unknown cost shows nothing, never $0.00', () => {
    for (const record of [null, runRecord('r-1'), runRecord('r-1', { calls: [turn(null)] })]) {
      const html = show(reviewing({ record }))
      expect(html).not.toContain('Cost')
      expect(html).not.toContain('$0.00')
    }
  })

  test('a cost with a turn that did not report one says at least', () => {
    const html = show(reviewing({ record: runRecord('r-1', { calls: [turn(0.84), turn(null)] }) }))
    expect(html).toContain('Cost at least $0.84')
  })

  test('a real cost of zero shows as $0.00, since it was reported', () => {
    expect(show(reviewing({ record: runRecord('r-1', { calls: [turn(0)] }) }))).toContain('Cost $0.00')
  })

  test('Send back says where the send-back stops, and is off with the reason when the amount is not good', () => {
    const good = show(reviewing({ budget: '1.25' }))
    expect(good).toContain('The send-back stops at $1.25.')
    const bad = show(reviewing({ budget: '0' }))
    expect(bad).toMatch(/<button[^>]*disabled[^>]*>Send back<\/button>/)
    expect(bad).not.toContain('The send-back stops at')
    expect(bad.match(/The budget must be above \$0\./g)).toHaveLength(2)
  })
})

describe('the follow-ups of a run on the review card (ts-0240-fu)', () => {
  const ended = run('r-1', 'scratch:1', { state: { state: 'ended', outcome: 'done' } })
  const privateOne: FollowUp = {
    key: 'plan:ts-0301-bb',
    id: 'ts-0301-bb',
    title: 'The parser drops a comma',
    brief: 'Stop the parser dropping the comma in a list.',
    where: 'private',
    path: 'private:epics/ep-006-wq-task-board/tasks/ts-0301-bb-the-parser-drops-a-comma.md',
    version: 'v-301',
  }
  const keptOne: FollowUp = {
    ...privateOne,
    key: 'plan:ts-0303-dd',
    id: 'ts-0303-dd',
    title: 'Name the flags',
    brief: null,
    where: 'kept',
    path: '.collide/planning/epics/ep-006-wq-task-board/tasks/ts-0303-dd.md',
  }
  const branchOne: FollowUp = {
    key: 'plan:ts-0302-cc',
    id: 'ts-0302-cc',
    title: 'Document the flags',
    brief: 'Say what each flag does.',
    where: 'branch',
    path: '.collide/planning/epics/ep-006-wq-task-board/tasks/ts-0302-cc-document-the-flags.md',
    version: 'v-302',
  }
  const reviewing = (over: Partial<LoopState> = {}) =>
    stateOf({
      ...withBoard,
      followed,
      run: ended,
      items: [reviewItem('q-review', 'r-1', 'scratch:1')],
      diff: diff(),
      ...over,
    })

  test('a capped diff says the branch\'s plan items may be missing, beside the follow-ups', () => {
    const html = show(reviewing({ diff: { ...diff(), more: 4 }, followUps: [privateOne] }))
    expect(html).toContain(
      'The branch changes 4 more files than Collide lists; plan items among them are not shown.',
    )
  })

  test('one file left out is said in the singular, and with no follow-up the note still shows', () => {
    const html = show(reviewing({ diff: { ...diff(), more: 1 } }))
    expect(html).toContain('The branch changes 1 more file than Collide lists; plan items among them are not shown.')
  })

  test('a diff that is not capped has no such note', () => {
    expect(show(reviewing({ followUps: [privateOne] }))).not.toContain('than Collide lists')
  })

  test('a run that left none has no section', () => {
    expect(show(reviewing())).not.toContain('Follow-ups')
  })

  test('each line has the id, the title and the description', () => {
    const html = show(reviewing({ followUps: [privateOne, branchOne] }))
    expect(html).toContain('Follow-ups (2)')
    for (const text of ['ts-0301-bb', 'The parser drops a comma', 'Stop the parser dropping the comma in a list.']) {
      expect(html).toContain(text)
    }
    for (const text of ['ts-0302-cc', 'Document the flags', 'Say what each flag does.']) expect(html).toContain(text)
  })

  test('a private one has Keep in the plan, and one the branch adds says it comes with Accept', () => {
    const html = show(reviewing({ followUps: [privateOne, branchOne] }))
    expect(html.match(/<button[^>]*>Keep in the plan<\/button>/g)).toHaveLength(1)
    expect(html).toContain('Comes with Accept')
  })

  test('a kept one says where the file is and that it is not committed, with no Keep', () => {
    const html = show(reviewing({ followUps: [keptOne] }))
    expect(html).toContain('.collide/planning/epics/ep-006-wq-task-board/tasks/ts-0303-dd.md')
    expect(html).toContain('not committed')
    expect(html).not.toContain('Keep in the plan')
  })

  test('a follow-up with no description shows none', () => {
    expect(show(reviewing({ followUps: [keptOne] }))).not.toContain('null')
  })

  test('a follow-up that could not be read says so', () => {
    const html = show(reviewing({ followUpsProblem: 'the daemon is busy' }))
    expect(html).toContain('Collide could not read the follow-ups.')
    expect(html).toContain('the daemon is busy')
  })

  test('the question names how many are not in the plan and has three answers', () => {
    const html = show(reviewing({ followUps: [privateOne, privateOne, keptOne], askingAccept: true }))
    expect(html).toContain('This run filed 2 follow-ups that are not in your plan.')
    const answers = ['Keep the follow-ups and accept the run', 'Accept the run, leave the follow-ups private', 'Cancel']
    for (const name of answers) {
      expect(html, name).toMatch(new RegExp(`<button[^>]*>${name}</button>`))
    }
  })

  test('the question for one says one', () => {
    const html = show(reviewing({ followUps: [privateOne], askingAccept: true }))
    expect(html).toContain('This run filed 1 follow-up that is not in your plan.')
  })

  test('no question is on the card until Accept asks it', () => {
    const html = show(reviewing({ followUps: [privateOne] }))
    expect(html).not.toContain('This run filed')
  })

  test('discard says the private follow-ups stay private, and that the branch\'s plan items go with it', () => {
    const html = show(reviewing({ followUps: [privateOne, branchOne], confirmingDiscard: true }))
    expect(html).toContain('Follow-ups it filed stay private: they are not in the agent&#x27;s copy')
    expect(html).toContain('Plan items on its branch are deleted with it')
  })

  test('discard says nothing of follow-ups when there are none', () => {
    const html = show(reviewing({ confirmingDiscard: true }))
    expect(html).not.toContain('stay private')
    expect(html).not.toContain('Plan items')
  })
})

describe('the card of a source that could not be checked (ts-0289-fe; mock note 100)', () => {
  const item = sourceCheckItem('b-1', 'github', { title: 'Sign in again to check github', since_ms: NOW - 5_000 })
  const facts = { 'source-check:b-1:github': { pack: 'collide/github', kept: 3 } }
  const waiting = (items = [item], sourceFacts: LoopState['sourceFacts'] = facts) =>
    stateOf({ ...withBoard, items, sourceFacts })
  const calls: string[] = []
  const record = (name: string) => async (id: string) => {
    calls.push(`${name} ${id}`)
  }
  const cardOf = (over: Partial<Parameters<typeof SourceCheckCard>[0]> = {}) =>
    SourceCheckCard({
      item,
      facts: facts['source-check:b-1:github'],
      sending: false,
      actions: { retry: record('retry'), dismiss: record('dismiss') },
      ...over,
    })

  test('is a card of its own, not a row of Also waiting, headed Source unreachable with the pack and the time', () => {
    const html = show(waiting())
    expect(html).toContain('aria-label="A source that could not be checked"')
    expect(html).toContain('Source unreachable')
    expect(html).toContain('collide/github · since ')
    expect(html).not.toContain('Also waiting')
    expect(html).not.toContain('This page cannot answer this one yet.')
  })

  test('the title is the item\'s, and the reason is its detail with backticked commands as code', () => {
    const html = show(waiting())
    expect(html).toContain('<b>Sign in again to check github</b>')
    expect(html).toContain('<code class="font-mono">gh auth login</code>')
  })

  test('a reason that quotes a command has a Copy button for it, and the app names no command of its own', () => {
    expect(show(waiting())).toContain('>Copy the command</button>')
    const plain = sourceCheckItem('b-1', 'github', { detail: 'GitHub could not be reached' })
    const html = show(waiting([plain], { [plain.id]: { pack: 'collide/github', kept: 3 } }))
    expect(html).not.toContain('>Copy the command</button>')
    expect(html).not.toContain('gh auth')
  })

  test('says how many tasks of it stay on the board, and that nothing is removed', () => {
    expect(show(waiting())).toContain('3 tasks from it stay on the board as of the last check. Nothing is removed.')
    const one = show(waiting([item], { [item.id]: { pack: 'collide/github', kept: 1 } }))
    expect(one).toContain('1 task from it stays on the board as of the last check. Nothing is removed.')
  })

  test('with no task, or none known, it says only that nothing is removed', () => {
    for (const kept of [0, null]) {
      const html = show(waiting([item], { [item.id]: { pack: 'collide/github', kept } }))
      expect(html).not.toContain('stay on the board')
      expect(html).toContain('Nothing is removed.')
    }
  })

  test('with no facts at all the card still says what the item says, with no pack and no count', () => {
    const html = show(waiting([item], {}))
    expect(html).toContain('Source unreachable')
    expect(html).toContain('since ')
    expect(html).not.toContain('collide/github')
    expect(html).toContain('Nothing is removed.')
  })

  test('offers Retry and Dismiss, each with what it does, and nothing else', () => {
    expect(buttonsOf(cardOf()).map((b) => b.name)).toEqual(['Retry', 'Dismiss the card'])
    const html = show(waiting())
    expect(html).toContain('Checks github now. A good check clears this card.')
    expect(html).toContain('Hides it until the source is fresh and fails again. A restart shows it again.')
  })

  test('each button calls its action with the item\'s id', () => {
    calls.length = 0
    const buttons = buttonsOf(cardOf())
    buttons[0]!.click()
    buttons[1]!.click()
    expect(calls).toEqual(['retry source-check:b-1:github', 'dismiss source-check:b-1:github'])
  })

  test('the buttons are off while an answer is on its way', () => {
    expect(buttonsOf(cardOf({ sending: true })).map((b) => b.disabled)).toEqual([true, true])
  })

  test('a run\'s own item does not change: the card is for this kind only', () => {
    const html = show(stateOf({ ...withBoard, items: [confirmationItem('c-1', 'plan:pr-1')] }))
    expect(html).not.toContain('Source unreachable')
  })
})

describe('the card of a status the board does not map (ts-0300-rw; mock note 108)', () => {
  const item = statusCheckItem('b-1', 'github', 'Review', { since_ms: NOW - 5_000 })
  const facts = { [item.id]: { pack: 'collide/github', kept: 2 } }
  const waiting = (items = [item], sourceFacts: LoopState['sourceFacts'] = facts) =>
    stateOf({ ...withBoard, items, sourceFacts })
  const calls: string[] = []
  const cardOf = (over: Partial<Parameters<typeof StatusCheckCard>[0]> = {}) =>
    StatusCheckCard({
      item,
      facts: facts[item.id],
      sending: false,
      actions: {
        dismiss: async (id: string) => {
          calls.push(`dismiss ${id}`)
        },
      },
      ...over,
    })

  test('is a card of its own, headed Status not mapped with the pack, not a row of Also waiting', () => {
    const html = show(waiting())
    expect(html).toContain('aria-label="A project status the board does not map"')
    expect(html).toContain('Status not mapped')
    expect(html).toContain('collide/github')
    expect(html).not.toContain('Also waiting')
    expect(html).not.toContain('This page cannot answer this one yet.')
  })

  test('the title is the item\'s, and the words name the status as code and say the tasks count as backlog', () => {
    const html = show(waiting())
    expect(html).toContain('<b>Review is not mapped in github</b>')
    expect(html).toContain('<code class="font-mono">Review</code>')
    expect(html).toContain('Its 2 tasks show in a column of its own and count as backlog.')
    expect(html).toContain('Add it under the category you want, in <code class="font-mono">board.yaml</code>.')
  })

  test('says one task in the singular, and with none or none known says only that they count as backlog', () => {
    const one = show(waiting([item], { [item.id]: { pack: 'collide/github', kept: 1 } }))
    expect(one).toContain('Its 1 task shows in a column of its own and counts as backlog.')
    for (const kept of [0, null]) {
      const html = show(waiting([item], { [item.id]: { pack: 'collide/github', kept } }))
      expect(html).toContain('Its tasks show in a column of its own and count as backlog.')
    }
  })

  test('shows the snippet to put in board.yaml, with the status in it, in a block', () => {
    const html = show(waiting())
    expect(html).toContain('status_mapping:\n  github:\n    categories:\n      review: [Review]')
    expect(html).toMatch(/<pre[^>]*>status_mapping:/)
  })

  test('says a category write never writes the status, and a person can still pick it by name', () => {
    expect(show(waiting())).toContain(
      'A category op, such as Done from a menu, never writes Review. A person can still pick it by name.',
    )
  })

  test('offers Dismiss the card, with what it does, and nothing else of its own', () => {
    expect(buttonsOf(cardOf()).map((b) => b.name)).toEqual(['Dismiss the card'])
    expect(show(waiting())).toContain('Hides it until a restart. The column stays marked.')
  })

  test('has a Copy the snippet button, which is not a Retry', () => {
    const html = show(waiting())
    expect(html).toContain('>Copy the snippet</button>')
    expect(html).not.toContain('Retry')
  })

  test('Dismiss calls its action with the item\'s id, and is off while an answer is on its way', () => {
    calls.length = 0
    buttonsOf(cardOf())[0]!.click()
    expect(calls).toEqual(['dismiss status-check:b-1:github:Review'])
    expect(buttonsOf(cardOf({ sending: true })).map((b) => b.disabled)).toEqual([true])
  })

  test('with no facts at all the card still says what the item says, with no pack and no count', () => {
    const html = show(waiting([item], {}))
    expect(html).toContain('Status not mapped')
    expect(html).toContain('<b>Review is not mapped in github</b>')
    expect(html).not.toContain('collide/github')
    expect(html).toContain('Its tasks show in a column of its own and count as backlog.')
  })

  test('a source check keeps its own card beside it, and each is told by its kind', () => {
    const source = sourceCheckItem('b-1', 'github')
    const html = show(waiting([source, item], { ...facts, [source.id]: { pack: 'collide/github', kept: 3 } }))
    expect(html).toContain('aria-label="A source that could not be checked"')
    expect(html).toContain('aria-label="A project status the board does not map"')
  })

  test('a status with a space or a mark in it is quoted in the snippet, so the YAML reads it back whole', () => {
    expect(mappingSnippet('In progress')).toContain('review: [In progress]')
    expect(mappingSnippet("Won't do")).toContain('review: ["Won\'t do"]')
    expect(mappingSnippet('QA: second pass')).toContain('review: ["QA: second pass"]')
    expect(mappingSnippet('A, B')).toContain('review: ["A, B"]')
  })
})


// The four list states of the Queue (ts-0309-ga; note 106; the mock's `s-states-queue`).
describe('the Queue as a list', () => {
  test('denied: a neutral note naming who must act, with Review and trust…, and never an alert', () => {
    let trusted = 0
    const html = renderToString(
      <RunPages state={stateOf()} actions={actions} nowMs={NOW} onTrust={() => (trusted += 1)} />,
    )
    expect(html).toContain('role="note"')
    expect(html).toContain('data-tone="info"')
    expect(html).toContain("This board&#x27;s packs are not trusted yet.")
    expect(html).toContain('A pack runs code on this Mac, so Collide asks nothing of it until you trust it.')
    expect(html).toContain('Review and trust…')
    expect(html).not.toContain('role="alert"')
    expect(trusted).toBe(0)
  })

  test('denied gives way to cards that wait: the list shows them', () => {
    const html = renderToString(
      <RunPages
        state={stateOf({ items: [permissionItem('q-1', 'r-1', 'scratch:1')] })}
        actions={actions}
        nowMs={NOW}
        onTrust={() => {}}
      />,
    )
    expect(html).not.toContain('not trusted yet')
  })

  test('the state is one of the four, error first, then loading, denied and read', () => {
    const retry = () => {}
    const trust = () => {}
    const base = { loading: false, problem: null, connection: 'live' as const, readAt: 5 }
    expect(queueListState({ ...base, problem: 'no' }, retry, trust)).toMatchObject({ kind: 'error', reason: 'no', asOf: 5 })
    expect(queueListState({ ...base, connection: 'lost' }, retry, trust).kind).toBe('error')
    expect(queueListState({ ...base, loading: true }, retry, trust).kind).toBe('loading')
    expect(queueListState(base, retry, trust).kind).toBe('denied')
    expect(queueListState(base, retry, null).kind).toBe('read')
  })

  test('Retry reads the Queue again', () => {
    const state = queueListState({ loading: false, problem: 'x', connection: 'live', readAt: null }, () => {
      void actions.refreshBoards()
    }, null)
    const before = retried
    if (state.kind === 'error') state.onRetry()
    expect(retried).toBe(before + 1)
  })
})
