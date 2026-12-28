// Unit and SSR tests for ask_human cards in the Overview Queue.
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { Queue, type QueueActions, answersInList } from '../src/loop/Queue.tsx'
import type { QueueItem } from '../src/loop/types.ts'

const noop = async () => {}
const actions: QueueActions = {
  allowOnce: noop,
  deny: noop,
  accept: noop,
  acceptLeavingPrivate: noop,
  keepAndAccept: noop,
  cancelAccept: () => {},
  keepFollowUp: noop,
  dismiss: noop,
  proceed: noop,
  stopItem: noop,
  answerText: async () => null,
  reprompt: noop,
  discard: noop,
  keep: () => {},
  pickFile: noop,
  openItem: noop,
  dismissRefusal: () => {},
  allowHostForRun: noop,
  allowHostForPhase: noop,
  denyHost: noop,
  retry: noop,
  dismissSourceCheck: noop,
  dismissStatusCheck: noop,
  answerSourceCheck: noop,
  answerStatusCheck: noop,
} as unknown as QueueActions

const askItem: QueueItem = {
  id: 'run-1-ask-ask_acceptance',
  kind: 'ask_human',
  run: 'run-1',
  task: 'plan:ts-0563-sp',
  phase: 'acc',
  title: 'One or more acceptance criteria are unmet or unverified; Proceed to fix them, Dismiss to close with carries, or Stop',
  show: ['acceptance/acceptance.md'],
  answers: ['proceed', 'dismiss', 'stop', 'text'],
  since_ms: 1_000,
  untrusted_input: false,
}

describe('ask_human queue card', () => {
  test('is answerable inline in the Overview list', () => {
    expect(answersInList(askItem)).toBe(true)
  })

  test('renders Proceed, Dismiss, Stop run, report path, and reply form', () => {
    const html = renderToString(
      <Queue
        open={askItem}
        others={[]}
        diff={null}
        diffProblem={null}
        followUps={[]}
        followUpsProblem={null}
        askingAccept={false}
        picked={null}
        patch={null}
        sending={false}
        confirmingDiscard={false}
        budget={{ usd: 6 }}
        record={null}
        hostRefusal={null}
        sourceFacts={{}}
        actions={actions}
        listState={{ kind: 'read' }}
      />,
    )
    expect(html).toContain('acceptance/acceptance.md')
    expect(html).toContain('Proceed')
    expect(html).toContain('Dismiss')
    expect(html).toContain('Stop run')
    expect(html).toContain('Send reply')
    expect(html).not.toContain('This page cannot answer this one yet.')
  })
})
