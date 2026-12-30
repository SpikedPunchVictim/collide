// Unit and SSR tests for questions_keep cards in the Queue.
import type { ReactElement, ReactNode } from 'react'
import { isValidElement } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, test, vi } from 'vitest'
import { Queue, type QueueActions, answersInList } from '../src/loop/Queue.tsx'
import type { QueueItem } from '../src/loop/types.ts'

const noop = async () => {}
const makeActions = (answerText?: QueueActions['answerText']): QueueActions =>
  ({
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
    answerText,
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
  }) as unknown as QueueActions

const questionsKeepItem: QueueItem = {
  id: 'questions-keep:b-alpha:plain',
  kind: 'questions_keep',
  source: 'plain',
  title: 'Where should Collide keep run questions for plain?',
  detail: 'The `plain` provider asks you to choose where questions and answers from runs on this board are kept.',
  show: [],
  tokens: ['notes', 'items', 'local', 'none'],
  answers: ['text'],
  since_ms: 0,
  untrusted_input: false,
}

function renderQueue(props: {
  open: QueueItem | null
  others: readonly QueueItem[]
  sending?: boolean
  answerText?: QueueActions['answerText']
}) {
  return (
    <Queue
      open={props.open}
      others={props.others}
      diff={null}
      diffProblem={null}
      followUps={[]}
      followUpsProblem={null}
      askingAccept={false}
      picked={null}
      patch={null}
      sending={props.sending ?? false}
      confirmingDiscard={false}
      budget={{ usd: 6 }}
      record={null}
      hostRefusal={null}
      sourceFacts={{}}
      actions={makeActions(props.answerText)}
      listState={{ kind: 'read' }}
    />
  )
}

function findButton(node: ReactNode, label: string): ReactElement<{ disabled?: boolean; onClick?: () => void }> | null {
  if (Array.isArray(node)) {
    for (const child of node) {
      const found = findButton(child, label)
      if (found !== null) return found
    }
    return null
  }
  if (!isValidElement(node)) return null
  const el = node as ReactElement<{ children?: ReactNode; disabled?: boolean; onClick?: () => void }>
  if (el.props.children === label && typeof el.props.onClick === 'function') return el
  if (typeof el.type === 'function') {
    return findButton((el.type as (props: unknown) => ReactNode)(el.props), label)
  }
  return findButton(el.props.children, label)
}

describe('questions_keep queue card', () => {
  test('is answerable inline in the Overview list', () => {
    expect(answersInList(questionsKeepItem)).toBe(true)
  })

  test('renders detail, source, and choice buttons when listed in others', () => {
    const html = renderToString(renderQueue({ open: null, others: [questionsKeepItem], answerText: async () => null }))
    expect(html).toContain('Where should Collide keep run questions for plain?')
    expect(html).toContain('Where to keep questions · plain')
    expect(html).toContain('provider asks you to choose')
    for (const choice of ['notes', 'items', 'local', 'none']) {
      expect(html).toContain(`>${choice}</button>`)
    }
    expect(html).not.toContain('This page cannot answer this one yet.')
    expect(html).not.toContain('Also waiting')
  })

  test('renders interactive buttons wired to answerText', () => {
    const answerText = vi.fn(async () => null)
    const tree = renderQueue({ open: questionsKeepItem, others: [], answerText })
    const localButton = findButton(tree, 'local')
    expect(localButton).not.toBeNull()
    expect(localButton!.props.disabled).toBe(false)
    localButton!.props.onClick?.()
    expect(answerText).toHaveBeenCalledWith(questionsKeepItem.id, 'local')
  })

  test('disables choice buttons when sending or answerText is unavailable', () => {
    expect(findButton(renderQueue({ open: questionsKeepItem, others: [], sending: true, answerText: async () => null }), 'notes')?.props.disabled).toBe(true)
    expect(findButton(renderQueue({ open: questionsKeepItem, others: [], answerText: undefined }), 'notes')?.props.disabled).toBe(true)
  })
})
