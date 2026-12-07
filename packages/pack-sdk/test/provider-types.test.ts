import { expect, test } from 'vitest'
import type {
  ApplyParamsOutput,
  ApplyResultOutput,
  InitializeParamsInput,
  InitializeResultInput,
  ObserverAckOutput,
  ObserverEventOutput,
  PreviewResultOutput,
  SourceStaleOutput,
  TaskInvalidOutput,
  TaskOutput,
} from '../src/index.ts'

// These checks run in `pnpm typecheck`: vitest strips the types, so the `@ts-expect-error` lines are the assertions.

test('a provider with one kind and no links needs neither `kinds` nor `links`', () => {
  const result: InitializeResultInput = {
    scope: 'ref',
    idPattern: '^a$',
    shortIdPattern: '^b$',
    statuses: [{ name: 'ready', category: 'ready' }],
    capabilities: { watch: true },
  }
  // @ts-expect-error `scope` is required.
  const noScope: InitializeResultInput = { idPattern: '^a$', shortIdPattern: '^b$', statuses: [], capabilities: {} }
  expect([result.scope, noScope]).toHaveLength(2)
})

test('a field may declare a string label, and no other label', () => {
  const base = { scope: 'ref' as const, idPattern: '^a$', shortIdPattern: '^b$', statuses: [], capabilities: {} }
  const labelled: InitializeResultInput = { ...base, fields: [{ id: 'story_points', type: 'number', label: 'Points' }] }
  const plain: InitializeResultInput = { ...base, fields: [{ id: 'epic', type: 'string' }] }
  // @ts-expect-error a label is a string.
  const numeric: InitializeResultInput = { ...base, fields: [{ id: 'epic', type: 'string', label: 7 }] }
  expect([labelled, plain, numeric]).toHaveLength(3)
})

test('an apply result is ok, conflict or refused, each with its own payload', () => {
  const refused: ApplyResultOutput = { outcome: 'refused', message: 'illegal transition' }
  // @ts-expect-error a refusal carries a message.
  const noMessage: ApplyResultOutput = { outcome: 'refused' }
  // @ts-expect-error an outcome outside the three.
  const later: ApplyResultOutput = { outcome: 'later', message: 'm' }
  expect([refused.outcome, noMessage, later]).toHaveLength(3)
})

test('task.invalid and the observer lines carry their keys', () => {
  const invalid: TaskInvalidOutput = { path: 'a.md', checkout: null, reason: 'no title' }
  const event: ObserverEventOutput = {
    seq: 1,
    wall_ms: 1_700_000_000_000,
    actor: { kind: 'workflow', run: 'r-1' },
    experiment: null,
    body: { event: 'run.transition', run: 'r-1', from: null, to: { state: 'running' } },
  }
  const ack: ObserverAckOutput = { seq: 1 }
  // @ts-expect-error an acknowledgement names a sequence number.
  const bare: ObserverAckOutput = {}
  expect([invalid.reason, event.body.event, ack.seq, bare]).toHaveLength(4)
})

test('a preview answers ok, conflict or refused, like apply', () => {
  const ok: PreviewResultOutput = { outcome: 'ok', items: [], files: [] }
  // @ts-expect-error `ok` carries items and files.
  const bare: PreviewResultOutput = { outcome: 'ok' }
  expect([ok.outcome, bare]).toHaveLength(2)
})

test('an apply may carry the actor the daemon read, and an older call carries none', () => {
  const older: ApplyParamsOutput = { op: 'setStatus', id: 'pr-0003-km', args: {} }
  const person: ApplyParamsOutput = { op: 'setStatus', args: {}, actor: { kind: 'person', at: '2026-11-18' } }
  const agent: ApplyParamsOutput = {
    op: 'setStatus',
    args: {},
    actor: { kind: 'agent', at: '2026-11-18', run: 'r-0007' },
  }
  // @ts-expect-error a kind outside person and agent.
  const robot: ApplyParamsOutput = { op: 'setStatus', args: {}, actor: { kind: 'robot', at: '2026-11-18' } }
  // @ts-expect-error an actor has the date it asked on.
  const noDate: ApplyParamsOutput = { op: 'setStatus', args: {}, actor: { kind: 'person' } }
  expect([older.actor, person.actor?.kind, agent.actor?.run, robot, noDate]).toHaveLength(5)
})

test('initialize may carry the board, and a provider that is not sent one still type-checks', () => {
  const told: InitializeParamsInput = { root: '/r', board: { repos: ['acme/shop'], origin: 'acme/shop' } }
  const bare: InitializeParamsInput = { root: '/r' }
  // @ts-expect-error `origin` is a string or null, never a number.
  const bad: InitializeParamsInput = { root: '/r', board: { repos: [], origin: 7 } }
  expect([told.board?.origin, bare.board, bad]).toHaveLength(3)
})

test('a task may say who it came from, and a source.stale may say why and keep quiet', () => {
  const base = { aliases: [], collections: [], fields: {}, id: '1', key: 'g:1', labels: [], links: [], owners: [] }
  const rest = { state: { category: 'ready' as const, status: 'open' }, templateFields: {}, title: 't', version: 'v' }
  const from: TaskOutput = { ...base, ...rest, provenance: { author: 'ann', association: 'MEMBER' } }
  const nobody: TaskOutput = { ...base, ...rest }
  const stale: SourceStaleOutput = { reason: 'slow down', cause: 'rate_limit', quiet: true }
  const plain: SourceStaleOutput = { reason: 'gone' }
  // @ts-expect-error a cause is one of the five words.
  const odd: SourceStaleOutput = { reason: 'gone', cause: 'weather' }
  expect([from.provenance?.author, nobody.provenance, stale.cause, plain.quiet, odd]).toHaveLength(5)
})
