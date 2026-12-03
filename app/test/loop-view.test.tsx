import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { LoopPage, type LoopActions } from '../src/loop/LoopPage.tsx'
import { type LoopState, initialLoopState } from '../src/loop/index.ts'
import type { FollowUp } from '../src/loop/types.ts'
import { versionChips } from '../src/loop/words.ts'
import {
  board,
  claude,
  confirmationItem,
  diff,
  fileRun,
  permissionItem,
  reviewItem,
  run,
  runRecord,
  turn,
} from './support/loop-world.ts'

// What the page says in words, drawn with no browser (`renderToString`, as `app-shell.test.tsx` does). Clicks need a
// browser: `ts-0082-fp` drives them. The state is built here and the page is a function of it.

const NOW = 10_000_000
const none = async () => {}
const actions: LoopActions = {
  chooseBoard: () => {},
  openFolder: none,
  startRun: async () => true,
  allowOnce: none,
  deny: none,
  accept: none,
  acceptLeavingPrivate: none,
  keepAndAccept: none,
  cancelAccept: () => {},
  keepFollowUp: none,
  dismiss: none,
  reprompt: none,
  discard: none,
  keep: () => {},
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

const show = (state: LoopState) => renderToString(<LoopPage state={state} actions={actions} nowMs={NOW} />)

const followed = { board: 'b-1', task: 'scratch:1', prompt: 'Fix the typo in the readme', run: 'r-1' }
const withBoard = { boards: [board('b-1', '/work/repo')], boardId: 'b-1' }

describe('the page before there is a run', () => {
  test('with no repository it says to choose one or type a folder, and the prompt cannot be sent', () => {
    const html = show(stateOf())
    expect(html).toContain('Choose a repository')
    expect(html).toContain('aria-label="Folder path"')
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Start<\/button>/)
  })

  test('with a repository the prompt box is named, and the boards are listed by their folders', () => {
    const html = show(stateOf({ boards: [board('b-1', '/work/one'), board('b-2', '/work/two')], boardId: 'b-1' }))
    expect(html).toContain('aria-label="What should the agent do?"')
    expect(html).toContain('aria-label="Repository"')
    expect(html).toContain('/work/one')
    expect(html).toContain('/work/two')
  })

  test('while it loads it says so', () => {
    expect(show(stateOf({ loading: true }))).toContain('Loading')
  })

  test('a folder that could not be opened says why', () => {
    const html = show(stateOf({ folderProblems: ['This folder is not a git repository.'] }))
    expect(html).toContain('This folder is not a git repository.')
  })

  test('a load that failed says so, in an alert', () => {
    const html = show(stateOf({ problem: 'Could not reach Collide: the daemon is not running' }))
    expect(html).toMatch(/role="alert"[^>]*>[^<]*Could not reach Collide: the daemon is not running/)
  })

  test('a stream that is down says the page may be behind', () => {
    const html = show(stateOf({ connection: 'lost' }))
    expect(html).toMatch(/role="status"[^>]*>[^<]*Lost contact with Collide/)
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
    for (const detail of ['r-1</', '/tmp/work/r-1', 'session-r-1', 'scratch:1']) {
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
    expect(html).toMatch(/<button[^>]*>Allow once<\/button>/)
    expect(html).toMatch(/<button[^>]*>Deny<\/button>/)
    expect(html).not.toMatch(/always/i)
  })

  test('flags input that came from text Collide does not trust', () => {
    const state = asking({ command: 'curl x' })
    const flagged = { ...state, items: [{ ...state.items[0]!, untrusted_input: true }] }
    expect(show(flagged)).toContain('came from text Collide does not trust')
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
    expect(html).toMatch(/<button[^>]*>Accept<\/button>/)
    expect(html).toMatch(/<button[^>]*>Send back<\/button>/)
    expect(html).toMatch(/<button[^>]*>Discard<\/button>/)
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
    expect(html).toMatch(/<button[^>]*>Keep it<\/button>/)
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

  test('a refusal has a button that dismisses it', () => {
    const html = show(reviewing({ refusal: 'Git could not read the branch.' }))
    expect(html).toMatch(/role="alert"[^>]*>Git could not read the branch\.<\/p><button[^>]*>Dismiss<\/button>/)
  })

  test('with no confirmation asked the first discard button is plain', () => {
    expect(show(reviewing())).not.toContain('Yes, delete this work')
  })

  test('a refused answer shows its reason in an alert, and the item and its buttons stay', () => {
    const html = show(reviewing({ refusal: 'Your checkout is on `dev`. Switch to `main`, then accept again.' }))
    expect(html).toMatch(/role="alert"[^>]*>[^<]*Your checkout is on/)
    expect(html).toMatch(/<button[^>]*>Accept<\/button>/)
  })

  test('says what an answer did', () => {
    const html = show(stateOf({ ...withBoard, notice: 'Accepted. The work is merged into your checkout.' }))
    expect(html).toMatch(/role="status"[^>]*>[^<]*Accepted\. The work is merged/)
  })

  test('buttons are off while an answer is on its way', () => {
    const html = show(reviewing({ sending: true }))
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Accept<\/button>/)
  })

  test('another item of the Queue is listed, and one with a run can be opened', () => {
    const html = show(
      reviewing({
        items: [reviewItem('q-review', 'r-1', 'scratch:1'), reviewItem('q-other', 'r-2', 'scratch:2')],
      }),
    )
    expect(html).toContain('Also waiting')
    expect(html).toMatch(/<button[^>]*>Open<\/button>/)
  })

  test('an item the page cannot answer says so and offers no answer', () => {
    const resumable = reviewItem('q-c', 'r-1', 'scratch:1', ['resume'])
    const conflict = { ...resumable, kind: 'conflict' as const, title: 'A conflict' }
    const html = show(reviewing({ items: [conflict] }))
    expect(html).toContain('A conflict')
    expect(html).toContain('This page cannot answer this one yet')
    expect(html).not.toMatch(/<button[^>]*>Accept<\/button>/)
  })
})

describe('a confirmation the CLI asked for', () => {
  const asked = confirmationItem('confirm-1', 'plan:pr-0003-km')

  test('is listed with its own title, the words for its kind, and an Accept and a Dismiss', () => {
    const html = show(stateOf({ ...withBoard, items: [asked] }))
    expect(html).toContain('Also waiting')
    expect(html).toContain('Confirm: accept proposal plan:pr-0003-km')
    expect(html).toContain('Needs your confirmation')
    expect(html).toMatch(/<button[^>]*>Accept<\/button>/)
    expect(html).toMatch(/<button[^>]*>Dismiss<\/button>/)
    expect(html).not.toContain('This page cannot answer this one yet')
  })

  test('offers no Open, because it has no run', () => {
    const html = show(stateOf({ ...withBoard, items: [asked] }))
    expect(html).not.toMatch(/<button[^>]*>Open<\/button>/)
  })

  test('has its buttons off while an answer is on its way', () => {
    const html = show(stateOf({ ...withBoard, items: [asked], sending: true }))
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Accept<\/button>/)
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Dismiss<\/button>/)
  })

  test('offers only the answers its item takes', () => {
    const dismissOnly = { ...asked, answers: ['dismiss' as const] }
    const html = show(stateOf({ ...withBoard, items: [dismissOnly] }))
    expect(html).toMatch(/<button[^>]*>Dismiss<\/button>/)
    expect(html).not.toMatch(/<button[^>]*>Accept<\/button>/)
  })
})

describe('the two version chips', () => {
  test('in range: both chips, none flagged, with their names', () => {
    const html = show(stateOf({ versions: claude() }))
    expect(html).toContain('2.1.325')
    expect(html).toContain('latest 2.1.330')
    expect(html).toContain('aria-label="Claude version in use: 2.1.325"')
    expect(html).toContain('aria-label="Latest published Claude version: 2.1.330"')
    expect(html).not.toContain('Outside the tested range')
  })

  test('out of range: the in-use chip says so in words', () => {
    const html = show(stateOf({ versions: claude({ in_use: '2.2.0', in_tested_range: false }) }))
    expect(html).toContain('Outside the tested range')
  })

  test('with no version in use the chip says unknown, and is not marked out of range', () => {
    const html = show(stateOf({ versions: claude({ in_use: null, in_tested_range: null, in_use_error: 'not found' }) }))
    expect(html).toContain('unknown')
    expect(html).not.toContain('Outside the tested range')
  })

  test('with no published versions only the in-use chip shows', () => {
    const html = show(stateOf({ versions: claude({ published: null }) }))
    expect(html).toContain('2.1.325')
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
    const at = Date.UTC(2026, 10, 14, 9, 0, 0)
    const chips = versionChips(
      claude({ in_use: '2.2.0', in_tested_range: false, smoke: { passed: true, at_ms: at } }),
      NOW,
    )!
    expect(chips.inUse.flag).toBe('Outside the tested range')
    expect(chips.inUse.tooltip).toBe(
      'This version is outside the range Collide has tested. Tested from 2.1.300 through 2.1.330. ' +
        'The smoke check passed on 2026-11-14.',
    )
  })

  test('out of range with a smoke check that failed: why', () => {
    const chips = versionChips(
      claude({ in_tested_range: false, smoke: { passed: false, at_ms: 0, reason: 'no result event' } }),
      NOW,
    )!
    expect(chips.inUse.tooltip).toContain('The smoke check failed on 1970-01-01: no result event.')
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
    expect(html).toContain('Collide could not read the follow-ups: the daemon is busy')
  })

  test('the question names how many are not in the plan and has three answers', () => {
    const html = show(reviewing({ followUps: [privateOne, privateOne, keptOne], askingAccept: true }))
    expect(html).toContain('This run filed 2 follow-ups that are not in your plan.')
    for (const name of ['Keep them and accept', 'Accept, leave them private', 'Cancel']) {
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
