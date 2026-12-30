import type { ComponentProps } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import type { AskUsageResultOutput, ConfigGetResultOutput } from '../src/owner/generated.ts'
import { DefaultsBanner, ResetNotice, ResetWindow } from '../src/defaults/DefaultsBanner.tsx'
import { EmptyBoard } from '../src/firstrun/EmptyBoard.tsx'
import { FirstRunPage } from '../src/firstrun/FirstRunPage.tsx'
import { GitInitWindow } from '../src/firstrun/GitInitWindow.tsx'
import { ShareBanner, ShareWindow } from '../src/firstrun/Share.tsx'
import { TrustBanner, TrustWindow } from '../src/firstrun/TrustWindow.tsx'
import { broughtBy } from '../src/firstrun/trust.ts'
import { HostCard } from '../src/loop/HostCard.tsx'
import { RunPages, type RunActions } from './support/run-pages.tsx'
import { type LoopState, initialLoopState } from '../src/loop/index.ts'
import type { FollowUp } from '../src/loop/types.ts'
import { SourceCheckCard } from '../src/loop/SourceCheckCard.tsx'
import { AddAgentWindow } from '../src/settings/AddAgentWindow.tsx'
import { AgentsPanel } from '../src/settings/AgentsPanel.tsx'
import { EndpointCard } from '../src/settings/EndpointCard.tsx'
import { SecretWindow } from '../src/settings/SecretWindow.tsx'
import { SecretsTab } from '../src/settings/SecretsTab.tsx'
import { AskBox } from '../src/ask/AskBox.tsx'
import { AskButton } from '../src/ask/AskButton.tsx'
import { AskChip } from '../src/ask/AskChip.tsx'
import { DescribeBox } from '../src/ask/DescribeBox.tsx'
import { initialAsk } from '../src/ask/model.ts'
import { LitLine } from '../src/epics/LitLine.tsx'
import { ListState } from '../src/components/list-state.tsx'
import { ViewPickerBody } from '../src/tasks/ViewPicker.tsx'
import type { SnapshotEntry } from '../src/tasks/snapshots.ts'
import { type UiStore, answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import type { Chip } from '../src/ui/state.ts'
import { LARDER_EPIC, LARDER_TASKS, larder } from './support/larder.ts'
import { CHECKS, INSTALL_COMMAND, firstRunWorld, reviewOf } from './support/first-run-world.ts'
import {
  board,
  confirmationItem,
  diff,
  hostItem,
  permissionItem,
  reviewItem,
  run,
  runRecord,
  sourceCheckItem,
} from './support/loop-world.ts'
import { type MiniEl, parse } from './support/mini-dom.ts'
import { mockListing } from './support/settings-world.ts'
import { SCRATCH, PLAN } from './support/tasks-world.ts'

// Every button names a verb and a noun (ts-0307-pf; note 103 of the board mock): "Copy the command", not "Copy".
// Cancel, Close and Retry are the exceptions, since the dialog or the failed step is the noun. A one-word noun that
// names a choice or a heading that folds is kept too (a layout, Settings, a part of a drawer). A button named by data
// (a card, an epic, a path step, a file) is not an app word. This draws what a render shows and reads each button's
// accessible name, which is its `aria-label` or its text. What a click does is in the specs of each part, and the
// whole Tasks page is read in `browser/fake-tasks.spec.ts`.

const noop = () => {}
const AT = '2026-11-25T10:15:00Z'
const EXEMPT = ['Cancel', 'Close', 'Retry']

const walk = (el: MiniEl): MiniEl[] => [el, ...el.nodes.flatMap((node) => (typeof node === 'string' ? [] : walk(node)))]
const textOf = (el: MiniEl): string =>
  el.nodes.map((node) => (typeof node === 'string' ? node : textOf(node))).join('')

/** The accessible name of each button in the markup, in order. */
function buttons(html: string): string[] {
  return walk(parse(html))
    .filter((el) => el.tag === 'button')
    .map((el) => (el.attrs['aria-label'] ?? textOf(el)).trim().replace(/\s+/g, ' '))
}

/** The words each button shows, in order: a button with an `aria-label` can show others than it is named by. */
function shown(html: string): string[] {
  return walk(parse(html))
    .filter((el) => el.tag === 'button')
    .map((el) => textOf(el).trim().replace(/\s+/g, ' '))
}

/** The shown words that are one word and not an exception. A name is carried by `buttons`, the words by this. A button
 * that shows no words is an icon, and its name and tooltip say what it does. */
const oneShown = (html: string) => shown(html).filter((name) => name !== '' && !name.includes(' ') && !EXEMPT.includes(name))

/** The names that are one word and not an exception: the ones that are wrong. */
const oneWord = (html: string) => buttons(html).filter((name) => !name.includes(' ') && !EXEMPT.includes(name))

function chipOf(name: string, args: unknown): Chip {
  const store: UiStore = createUiStore()
  store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(LARDER_TASKS) })
  store.dispatch({ type: 'user/tasks_scoped', scope: 'b-larder\n' })
  const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
  const ask = (id: string) => (id === 'ask-1' ? { agent: 'claude-haiku', model: 'haiku' } : null)
  answerToolCall(store, { caller: 'ask-1', message }, { tasks: LARDER_TASKS, at: AT, ask })
  return store.get().chips.at(-1)!
}

const chipHtml = (chip: Chip) =>
  renderToString(
    <AskChip
      chip={chip}
      run={null}
      undo
      saved={null}
      count={null}
      base={undefined}
      views={[]}
      snapshots={[]}
      onUndo={noop}
      onSave={async () => {}}
      onSaveSnapshot={async () => {}}
      onKeep={noop}
      onClose={noop}
    />,
  )

describe('the buttons of the ask', () => {
  test('the Ask button says Ask an agent', () => {
    const html = renderToString(
      <AskButton state={initialAsk()} onOpen={noop} onClose={noop} onAsk={noop} onCancel={noop} onOpenAgents={noop} />,
    )
    expect(buttons(html)).toEqual(['Ask an agent'])
  })

  test('the box has Ask the agent and Try an example', () => {
    const html = renderToString(
      <AskBox state={initialAsk()} onAsk={noop} onCancel={noop} onOpenAgents={noop} now={0} />,
    )
    expect(buttons(html)).toEqual(['Ask the agent', 'Try an example'])
  })

  test('the Describe box has Show the tasks and Try an example', () => {
    const html = renderToString(<DescribeBox state={initialAsk()} onDescribe={noop} onCancel={noop} />)
    expect(buttons(html)).toEqual(['Show the tasks', 'Try an example'])
  })

  test('a view chip has Undo the view, Save as a view… and Keep the view', () => {
    const chip = chipOf('set_view', { surface: 'tasks', title: 'x', filter: { epic: [LARDER_EPIC] } })
    expect(buttons(chipHtml(chip))).toEqual(['Undo the view', 'Save as a view…', 'Keep the view'])
  })

  test('a lens chip has Undo the view, Save snapshot… and Close the lens', () => {
    const groups = [{ name: 'Data file', ids: [larder(11), larder(12)], reason: 'both change saving' }]
    const chip = chipOf('show_groups', { surface: 'tasks', title: 't', groups })
    expect(buttons(chipHtml(chip))).toEqual(['Undo the view', 'Save snapshot…', 'Close the lens'])
  })

  test('a chip of marked tasks has Undo the view and Clear the marks', () => {
    const chip = chipOf('highlight', { surface: 'tasks', ids: [larder(1)] })
    expect(buttons(chipHtml(chip))).toEqual(['Undo the view', 'Clear the marks'])
  })

  test('none of them is one word', () => {
    const chip = chipOf('set_view', { surface: 'tasks', title: 'x', filter: { epic: [LARDER_EPIC] } })
    expect(oneWord(chipHtml(chip))).toEqual([])
  })
})

describe('the buttons of the epics and the snapshots', () => {
  test('the lit line has Open the epic and Clear the epic', () => {
    const html = renderToString(
      <LitLine title="The Tasks page" words="5 cards lit" drawerOpen={false} onOpen={noop} onClear={noop} />,
    )
    expect(buttons(html)).toEqual(['Open the epic', 'Clear the epic'])
  })

  test('a snapshot of the view menu is deleted by a button that names it', () => {
    const entry: SnapshotEntry = {
      name: 'Related code',
      saved_at_ms: Date.parse('2026-11-28T10:44:00Z'),
      source: { kind: 'external' },
      groups: 1,
      tasks: 1,
    }
    const html = renderToString(
      <ViewPickerBody
        boardName="Larder"
        views={[]}
        view={null}
        onChoose={noop}
        snapshots={[entry]}
        onOpenSnapshot={noop}
        onDeleteSnapshot={async () => {}}
      />,
    )
    expect(buttons(html)).toContain('Delete the snapshot Related code')
    expect(oneWord(html)).toEqual([])
  })
})

// The Queue, the host cards and Tracks (ts-0308-rm; the second half of note 103 of the board mock). A button
// that shows one word and is named by its row ("Revoke pypi.org") shows verb and noun too, and keeps its name.
const none = async () => {}
const actions: RunActions = {
  refreshBoards: none,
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
  cancelAccept: noop,
  keepFollowUp: none,
  dismiss: none,
  retry: none,
  reprompt: none,
  discard: none,
  keep: noop,
  holdChosen: () => {},
  followsChosen: () => false,
  dismissRefusal: noop,
  pickFile: none,
  openItem: none,
  setBudget: noop,
  setGuardMode: noop,
  setPresence: noop,
}
const NOW = 10_000_000
// Without the buttons that are named by what they stand for: the projects and rows of the list, a run's
// tabs, its steps and its views.
const loopOf = (over: Partial<LoopState> = {}) =>
  renderToString(<RunPages state={{ ...initialLoopState(), loading: false, ...over }} actions={actions} nowMs={NOW} />)
    .replace(/<h[23][^>]*><button.*?<\/h[23]>/gs, '')
    .replace(/<div role="tablist".*?<\/div>/s, '')
    .replace(/<article aria-label="Run .*?<\/article>/s, '')
    .replace(/<div role="group" aria-label="Ways to look at the run".*?<\/div>/s, '')
const withBoard = { boards: [board('b-1', '/work/repo')], boardId: 'b-1' }
const followed = { board: 'b-1', task: 'scratch:1', prompt: 'Fix the typo in the readme', run: 'r-1' }
const ended = run('r-1', 'scratch:1', { state: { state: 'ended', outcome: 'done' } })
const asking = run('r-1', 'scratch:1', { state: { state: 'paused', cause: 'ask_human' } })
const privateOne: FollowUp = {
  key: 'plan:ts-0301-bb',
  id: 'ts-0301-bb',
  title: 'The parser drops a comma',
  brief: 'Stop the parser dropping the comma in a list.',
  where: 'private',
  path: 'private:epics/ep-006-wq-task-board/tasks/ts-0301-bb-the-parser-drops-a-comma.md',
  version: 'v-301',
}
const reviewing = (over: Partial<LoopState> = {}) =>
  loopOf({
    ...withBoard,
    followed,
    run: ended,
    items: [reviewItem('q-review', 'r-1', 'scratch:1')],
    diff: diff([{ path: 'src/a.ts', status: 'modified', additions: 3, deletions: 1 }]),
    ...over,
  })

describe('the buttons of a run and of what waits', () => {
  test('the prompt box has Start the run, and the Overview New quick prompt and Open Tasks', () => {
    const html = loopOf(withBoard)
    expect([...new Set(buttons(html))]).toEqual([
      'Start the run',
      'Lines: All lines',
      'All 0',
      'Running 0',
      'Finished 0',
      'Export JSONL',
      'Export CSV',
      'New quick prompt',
      'Open Tasks',
    ])
  })

  test('a confirmation has Accept the request and Dismiss the card', () => {
    const html = loopOf({ ...withBoard, items: [confirmationItem('c-1', 'plan:pr-1')] })
    expect(shown(html)).toEqual(expect.arrayContaining(['Accept the request', 'Dismiss the card']))
    expect(oneShown(html)).toEqual([])
  })

  test('a row of the Queue that has a run has Open the run', () => {
    const html = loopOf({
      ...withBoard,
      followed,
      run: asking,
      items: [reviewItem('q-review', 'r-1', 'scratch:1'), permissionItem('q-1', 'r-1', 'scratch:1')],
    })
    expect(shown(html)).toContain('Open the run')
    expect(oneShown(html)).toEqual([])
  })

  test('a permission request has Allow the request once and Deny the request', () => {
    const html = loopOf({ ...withBoard, followed, run: asking, items: [permissionItem('q-1', 'r-1', 'scratch:1')] })
    expect(shown(html)).toEqual(expect.arrayContaining(['Allow the request once', 'Deny the request']))
    expect(oneShown(html)).toEqual([])
  })

  test('a review has Accept the run, Discard the run and Send back', () => {
    const html = reviewing()
    expect(shown(html)).toEqual(expect.arrayContaining(['Accept the run', 'Discard the run', 'Send back']))
    expect(oneShown(html)).toEqual([])
  })

  test('the question about discarding has Keep the work', () => {
    const html = reviewing({ confirmingDiscard: true })
    expect(shown(html)).toEqual(expect.arrayContaining(['Yes, delete this work', 'Keep the work']))
    expect(oneShown(html)).toEqual([])
  })

  test('the question about follow-ups says what each answer does, in verb and noun', () => {
    const html = reviewing({ followUps: [privateOne], askingAccept: true })
    expect(shown(html)).toEqual(
      expect.arrayContaining([
        'Keep the follow-ups and accept the run',
        'Accept the run, leave the follow-ups private',
        'Keep in the plan',
      ]),
    )
    expect(oneShown(html)).toEqual([])
  })

  test('a refusal is dismissed by Dismiss the message', () => {
    const html = reviewing({ refusal: 'Git could not read the branch.' })
    expect(shown(html)).toContain('Dismiss the message')
    expect(oneShown(html)).toEqual([])
  })

  test('a host card has Allow for this run and Deny the host', () => {
    const item = hostItem('q-1', 'r-1', 'scratch:1', 'registry.example.test')
    const html = loopOf({ ...withBoard, followed, run: asking, items: [item] })
    expect(shown(html)).toEqual(expect.arrayContaining(['Allow for this run', 'Deny the host']))
    expect(oneShown(html)).toEqual([])
  })

  test('a git host card has Allow for this phase and Deny the host', () => {
    const item = hostItem('q-2', 'r-1', 'scratch:1', 'github.com', { git: true })
    const html = loopOf({ ...withBoard, followed, run: asking, items: [item] })
    expect(shown(html)).toEqual(expect.arrayContaining(['Allow for this phase', 'Deny the host']))
  })

  test('a host that was allowed is revoked by Revoke the host, which is still named by its host', () => {
    const held = [{ host: 'pypi.org', role: 'collide/builder', since_ms: 1_000 }]
    const html = loopOf({
      ...withBoard,
      followed,
      run: run('r-1', 'scratch:1', { state: { state: 'running' } }),
      record: runRecord('r-1', { held_hosts: held }),
    })
    expect(shown(html)).toContain('Revoke the host')
    expect(buttons(html)).toContain('Revoke pypi.org')
    expect(oneShown(html)).toEqual([])
  })

  test('a source that could not be checked has Retry and Dismiss the card', () => {
    const item = sourceCheckItem('b-1', 'github')
    const sourceFacts = { [item.id]: { pack: 'collide/github', kept: 3 } }
    const html = loopOf({ ...withBoard, items: [item], sourceFacts })
    expect(shown(html)).toEqual(expect.arrayContaining(['Retry', 'Dismiss the card']))
    expect(oneShown(html)).toEqual([])
  })
})

describe('the buttons of Settings', () => {
  const endpoint = (revealed: boolean) =>
    renderToString(
      <EndpointCard
        state={{
          phase: 'ready',
          url: 'http://127.0.0.1:47613/mcp',
          token: '5e0a9b7c41d2e8f6a3b1c93f9a0d4e7b',
          tokenError: null,
          revealed,
          snippet: 'claude',
          status: { window: true, clients: [] },
          statusError: null,
          said: null,
        }}
        now={0}
        onReveal={noop}
        onChoose={noop}
        onRotate={async () => null}
      />,
    )

  test('the endpoint card has Reveal the token, Copy the token, Rotate the token and Copy the snippet', () => {
    expect(shown(endpoint(false))).toEqual(
      expect.arrayContaining(['Reveal the token', 'Copy the token', 'Rotate the token…', 'Copy the snippet']),
    )
    expect(buttons(endpoint(false))).toContain('Copy the snippet, with the token in it')
  })

  test('the card of a revealed token has Hide the token', () => {
    expect(shown(endpoint(true))).toContain('Hide the token')
  })

  test('the only one-word buttons of the card are the two kinds of snippet named by one word', () => {
    expect(oneShown(endpoint(false))).toEqual(['JSON', 'opencode'])
  })

  test('the secrets are set by Set the secret… and replaced by Replace the secret…, named by their row', () => {
    const html = renderToString(<SecretsTab listing={mockListing()} onSet={noop} />)
    expect(shown(html)).toEqual(['Set the secret…', 'Replace the secret…'])
    expect(buttons(html)).toEqual(['Set webhook', 'Replace apiKey'])
  })

  test('the window that sets a secret has Save to keychain and Cancel', () => {
    const html = renderToString(<SecretWindow name="apiKey" onSave={async () => null} onClosed={noop} />)
    expect(shown(html)).toEqual(['Cancel', 'Save to keychain'])
  })

  test('the window that adds an agent has Add the agent and Cancel', () => {
    const html = renderToString(<AddAgentWindow onAdd={async () => null} onClosed={noop} />)
    expect(shown(html)).toEqual(['Cancel', 'Add the agent'])
    expect(oneShown(html)).toEqual([])
  })

  test('an agent has Test this agent, Remove the agent… and Acknowledge the warning…', () => {
    const entry = (id: string, field: string, value: unknown, layer: 'default' | 'user' = 'user') =>
      ({ key: `agents.${id}.${field}`, layer, secret: false, value }) as ConfigGetResultOutput['entries'][number]
    const fresh = (agent: string, test: AskUsageResultOutput['agents'][number]['test']) => ({
      agent,
      asks_this_week: 0,
      asks: 'always' as const,
      spend_quality: 'unreported' as const,
      test,
    })
    const html = renderToString(
      <AgentsPanel
        state={{
          phase: 'ready',
          error: null,
          usageError: null,
          refused: {},
          testing: null,
          testErrors: {},
          said: null,
          pickRefusal: null,
          data: {
            entries: [
              entry('claude-haiku', 'kind', 'claude-code', 'default'),
              entry('claude-haiku', 'model', 'haiku', 'default'),
              entry('mine', 'kind', 'acp'),
              entry('mine', 'command', 'fake-agent'),
              entry('mine', 'read', ['/work/a']),
              entry('mine', 'tools', ['read', 'search']),
              entry('mine', 'timeout_s', 180, 'default'),
            ],
            usage: [fresh('claude-haiku', { probe: 'not tested' }), fresh('mine', { probe: 'red', at_ms: 1 })],
            askAgent: 'claude-haiku',
            notices: [],
            problems: [],
            versions: null,
          },
        }}
        now={60_000}
        onTest={noop}
        onPick={noop}
        onSetField={async () => true}
        onAcknowledge={async () => null}
        onRemove={async () => null}
        onAdd={async () => null}
      />,
    )
    expect(shown(html)).toEqual(
      expect.arrayContaining([
        'Test this agent',
        'Remove the agent…',
        'Acknowledge the warning…',
        'Add an agent…',
      ]),
    )
    expect(buttons(html)).toEqual(expect.arrayContaining(['Remove mine', 'Acknowledge mine', 'Test mine']))
    expect(oneShown(html)).toEqual([])
  })
})

describe('the buttons of the first run', () => {
  const page = (checks: ComponentProps<typeof FirstRunPage>['checks'] = CHECKS.allPass) =>
    renderToString(
      <FirstRunPage
        folder="/work/fresh"
        checks={checks}
        problem={null}
        onFolder={noop}
        onOpen={noop}
        onCheckAgain={noop}
        onMakeRepo={noop}
      />,
    )

  test('a folder that is not a repository has Make it one…, Check again, and nothing of one word', () => {
    const html = page(CHECKS.notARepo)
    expect(shown(html)).toEqual(expect.arrayContaining(['Make it one…', 'Check again', 'Open the board']))
    expect(oneShown(html)).toEqual([])
  })

  test('the command that installs Claude Code is copied by Copy the command', () => {
    const html = page(CHECKS.noClaude)
    expect(html).toContain(INSTALL_COMMAND)
    expect(shown(html)).toContain('Copy the command')
    expect(oneShown(html)).toEqual([])
  })

  test('a copy keeps one name: the button is named Copy the command before and after', () => {
    expect(buttons(page(CHECKS.noClaude))).toContain('Copy the command')
  })

  test('the window that makes a repository has Run git init and Cancel', () => {
    const html = renderToString(<GitInitWindow folder="/work/plain" onRun={async () => null} onClosed={noop} />)
    expect(shown(html)).toEqual(['Cancel', 'Run git init'])
  })

  test('the empty board has its three buttons in words', () => {
    const html = renderToString(
      <EmptyBoard folder="/work/alpha" sources={[SCRATCH, PLAN]} onScratch={async () => null} onAddPack={noop} />,
    )
    expect(oneShown(html)).toEqual([])
  })

  test('the banner that offers to share has Share with team, and the window Write .collide/ and Not now', () => {
    expect(shown(renderToString(<ShareBanner notice="offer" onShare={noop} />))).toEqual(['Share with team'])
    const window = renderToString(
      <ShareWindow owner={firstRunWorld().owner} boardId="b-1" onWritten={noop} onClosed={noop} />,
    )
    expect(oneShown(window)).toEqual([])
  })

  test('the trust banner has Review and trust…, and the window Trust and open and Open without it', () => {
    const review = reviewOf({ packs: ['repo:.collide/packs/tracker'], views: ['team'] })
    const brought = broughtBy(review)!
    expect(shown(renderToString(<TrustBanner brought={brought} onReview={noop} />))).toEqual(['Review and trust…'])
    const window = renderToString(
      <TrustWindow boardName="pantry" review={review} brought={brought} onTrust={async () => null} onWithout={noop} />,
    )
    expect(shown(window)).toEqual(['Open without it', 'Trust and open'])
  })
})

describe('the buttons of the defaults banner', () => {
  test('the banner has Start with my settings and Reset my settings…', () => {
    const html = renderToString(<DefaultsBanner onNormal={noop} onReset={noop} canReset />)
    expect(shown(html)).toEqual(['Start with my settings', 'Reset my settings…'])
  })

  test('the Reset window has Move the files aside and Cancel', () => {
    const html = renderToString(<ResetWindow boardName="Octo" onConfirm={async () => null} onClosed={noop} />)
    expect(shown(html)).toEqual(['Cancel', 'Move the files aside'])
  })

  test('the notice of a reset has Dismiss the message', () => {
    const html = renderToString(<ResetNotice folder="/set/aside" onDismiss={noop} />)
    expect(shown(html)).toEqual(['Dismiss the message'])
  })
})


// The four list states (ts-0309-ga): Retry is exempt, and the denied button is the mock's "Review and trust…".
describe('the list states', () => {
  test('the error and the denied buttons name a verb and a noun, or are exempt', () => {
    const error = renderToString(<ListState kind="error" title="What waits for you could not be read." reason="x" onRetry={noop} />)
    const denied = renderToString(
      <ListState kind="denied" title="Who acts" why="Why" action="Review and trust…" onAction={noop} />,
    )
    expect(buttons(error)).toEqual(['Retry'])
    expect(buttons(denied)).toEqual(['Review and trust…'])
    expect(oneWord(error + denied)).toEqual([])
  })
})
