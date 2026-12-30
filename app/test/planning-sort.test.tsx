import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { shownChip } from '../src/ask/chip.ts'
import { loadTasks } from '../src/tasks/load.ts'
import { PlanningView } from '../src/planning/PlanningView.tsx'
import { featureRowsOf } from '../src/planning/model.ts'
import {
  SORT_REQUEST,
  hasSectionHeading,
  mergeWritesOf,
  nearDuplicateGroupsOf,
  nextSectionHeadingAfter,
  sortChipsOf,
  undoWritesForMove,
  undoWritesForSectionChip,
} from '../src/planning/sort.ts'
import { answerToolCall, corpusOf, createUiStore, featuresLensOf } from '../src/ui/index.ts'
import type { TaskOutput } from '../src/owner/generated.ts'
import { TasksWorld, PLAN, task } from './support/tasks-world.ts'

// Sort for features (ts-0436-wa; 0.11, revision 14): reducer and tool tests with no model and no browser over twelve
// features in four sections with one near-duplicate pair (`Settings` / `Setting`).

const EPIC = 'plan:ep-001-aa'
const AT = '2026-12-30T10:00:00Z'
const ASKS = { 'ask-1': { agent: 'claude', model: 'haiku' } } as const
const feat = (id: string, section: string, title: string, summary = `${title}.`) => ({ id, section, title, summary })

async function twelveFeatureWorld() {
  const world = new TasksWorld()
  world.sources = [PLAN]
  world.collections = [{ id: EPIC, title: 'Sort fixture', groups: [], path: 'epics/ep-001-aa/epic.md' }]
  world.listing = [
    task(EPIC, 'Sort fixture', 'active', 'active', { kind: 'epic' }),
    task('plan:pr-0001-aa', 'Proposal One', 'draft', 'active', {
      collections: [EPIC],
      kind: 'proposal',
      features: [
        feat('F1', 'Field', 'Column layout'),
        feat('F2', 'Field', 'Saved views'),
        feat('F3', 'Field', 'Filter bar'),
        feat('F4', 'Drawer', 'Copy details'),
        feat('F5', 'Drawer', 'Checklist'),
        feat('F6', 'Drawer', 'Trail view'),
      ],
    }),
    task('plan:pr-0002-bb', 'Proposal Two', 'draft', 'active', {
      collections: [EPIC],
      kind: 'proposal',
      features: [
        feat('F1', 'Settings', 'Theme switch'),
        feat('F2', 'Settings', 'Agents panel'),
        feat('F3', 'Settings', 'Hooks setup'),
        feat('F4', 'Setting', 'Key bindings'),
        feat('F5', 'Setting', 'Proxy hosts'),
        feat('F6', 'Setting', 'Cache path'),
      ],
    }),
    task('plan:pr-0003-cc', 'Dropped proposal', 'rejected', 'dropped', {
      collections: [EPIC],
      kind: 'proposal',
      features: [feat('F1', 'Gone', 'Should not appear')],
    }),
  ]
  world.sections = {
    sections: [
      { name: 'Field', featureCount: 3, proposalCount: 1, proposals: ['pr-0001-aa'] },
      { name: 'Drawer', featureCount: 3, proposalCount: 1, proposals: ['pr-0001-aa'] },
      { name: 'Settings', featureCount: 3, proposalCount: 1, proposals: ['pr-0002-bb'] },
      { name: 'Setting', featureCount: 3, proposalCount: 1, proposals: ['pr-0002-bb'] },
    ],
    nearDuplicates: [{ names: ['Settings', 'Setting'] }],
  }
  const data = await loadTasks(world.owner, 'b-alpha', null)
  const sections = await world.owner.rpc('task.sections', { board: 'b-alpha' })
  return { world, data, sections }
}

function callTool(store: ReturnType<typeof createUiStore>, tasks: readonly TaskOutput[], name: string, args: unknown) {
  return answerToolCall(
    store,
    { caller: 'ask-1', message: { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } } },
    { tasks, at: AT, ask: (id) => ASKS[id as keyof typeof ASKS] ?? null },
  )
}

const fid = (proposal: string, id: string) => `plan:${proposal}#${id}`
const words = (html: string) => html.replace(/<!-- -->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ')

describe('query and show_groups over features', () => {
  test('query(subject: "features") returns the twelve features and omits dropped proposals', async () => {
    const { data } = await twelveFeatureWorld()
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(data.corpus) })
    const reply = callTool(store, data.corpus, 'query', { subject: 'features' })
    expect(reply.isError).toBe(false)
    const body = JSON.parse(reply.content[0]!.text) as { total: number; rows: Array<{ id: string; section: string }> }
    expect(body.total).toBe(12)
    expect(body.rows.every((row) => !row.id.includes('pr-0003-cc'))).toBe(true)
    expect(body.rows.slice(0, 2).map((row) => row.id)).toEqual([fid('pr-0001-aa', 'F1'), fid('pr-0001-aa', 'F2')])
    expect(callTool(store, data.corpus, 'query', { subject: 'features', filter: { text: 'x' } }).isError).toBe(true)
  })

  test('show_groups(surface: "features") sets the features lens without polluting the Tasks chip', async () => {
    const { data } = await twelveFeatureWorld()
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(data.corpus) })

    const bad = callTool(store, data.corpus, 'show_groups', {
      surface: 'features',
      title: 'Bad',
      groups: [{ name: 'Field', ids: ['plan:pr-0001-aa#F99'], reason: 'nope' }],
    })
    expect(bad.isError).toBe(true)
    expect(bad.content[0]!.text).toContain('unknown feature id')

    const reply = callTool(store, data.corpus, 'show_groups', {
      surface: 'features',
      title: 'Tidy sections',
      groups: [
        { name: 'Field', ids: [fid('pr-0001-aa', 'F1'), fid('pr-0001-aa', 'F2'), fid('pr-0001-aa', 'F3')], reason: 'Board UI' },
        { name: 'Drawer', ids: [fid('pr-0001-aa', 'F4'), fid('pr-0001-aa', 'F5'), fid('pr-0001-aa', 'F6')], reason: 'Detail pane' },
        {
          name: 'Settings',
          ids: [
            fid('pr-0002-bb', 'F1'),
            fid('pr-0002-bb', 'F2'),
            fid('pr-0002-bb', 'F3'),
            fid('pr-0002-bb', 'F4'),
            fid('pr-0002-bb', 'F5'),
            fid('pr-0002-bb', 'F6'),
          ],
          reason: 'One settings section',
        },
      ],
    })
    expect(reply.isError).toBe(false)
    expect(reply.content[0]!.text).toContain('3 groups, 12 features; 0 not grouped')
    expect(store.get().screen.lens.features?.groups).toHaveLength(3)
    expect(store.get().screen.lens.tasks).toBeNull()
    expect(shownChip(store.get())).toBeNull()

    store.dispatch({ type: 'user/lens_cleared', surface: 'features' })
    expect(store.get().screen.lens.features).toBeNull()
  })
})

describe('Sort chips, Undo writes, and near-duplicate merge', () => {
  test('turns diffs into move, rename and merge chips and builds exact Undo writes', async () => {
    const { data, sections } = await twelveFeatureWorld()
    const rows = featureRowsOf(data, sections)
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(data.corpus) })
    callTool(store, data.corpus, 'show_groups', {
      surface: 'features',
      title: 'Sorted features',
      groups: [
        // F1 moved out of Field -> Drawer (move chip), F2+F3 stay in Field.
        { name: 'Field', ids: [fid('pr-0001-aa', 'F2'), fid('pr-0001-aa', 'F3')], reason: 'Remaining board items' },
        // Whole Drawer renamed to Panel -> rename chip, plus F1 moved in -> move chip.
        {
          name: 'Panel',
          ids: [
            fid('pr-0001-aa', 'F1'),
            fid('pr-0001-aa', 'F4'),
            fid('pr-0001-aa', 'F5'),
            fid('pr-0001-aa', 'F6'),
          ],
          reason: 'Detail pane',
        },
        // Setting merged into Settings -> merge chip.
        {
          name: 'Settings',
          ids: [
            fid('pr-0002-bb', 'F1'),
            fid('pr-0002-bb', 'F2'),
            fid('pr-0002-bb', 'F3'),
            fid('pr-0002-bb', 'F4'),
            fid('pr-0002-bb', 'F5'),
            fid('pr-0002-bb', 'F6'),
          ],
          reason: 'Merge near-duplicates',
        },
      ],
    })
    const lens = store.get().screen.lens.features!
    const chips = sortChipsOf(lens, rows)
    expect(chips.map((chip) => chip.kind)).toEqual(['rename', 'move', 'merge'])

    const moveChip = chips.find((chip) => chip.kind === 'move')!
    expect(moveChip).toMatchObject({
      op: 'moveFeature',
      proposalKey: 'plan:pr-0001-aa',
      shortFeatureId: 'F1',
      from: 'Field',
      to: 'Panel',
      section: 'Panel',
    })
    expect(undoWritesForMove(moveChip, data)).toEqual([
      {
        op: 'moveFeature',
        id: 'plan:pr-0001-aa',
        args: { feature: 'F1', section: 'Field', before: 'F2', pruneEmpty: true },
      },
    ])

    const renameChip = chips.find((chip) => chip.kind === 'rename')!
    if (renameChip.kind !== 'rename') throw new Error('expected rename chip')
    expect(undoWritesForSectionChip(renameChip, data)).toEqual([
      { op: 'renameSection', source: 'plan', args: { from: 'Panel', to: 'Drawer' } },
    ])

    const mergeChip = chips.find((chip) => chip.kind === 'merge')!
    expect(mergeChip).toMatchObject({ op: 'renameSection', from: 'Setting', to: 'Settings' })
    expect(nearDuplicateGroupsOf(sections)).toEqual([['Settings', 'Setting']])
    expect(mergeWritesOf(['Settings', 'Setting'], 'Settings', 'plan')).toEqual([
      { op: 'renameSection', source: 'plan', args: { from: 'Setting', to: 'Settings' } },
    ])
  })

  test('renders Sort button, near-duplicate merge buttons, groups, chips, and Undo', async () => {
    const { data, sections } = await twelveFeatureWorld()
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(data.corpus) })
    callTool(store, data.corpus, 'show_groups', {
      surface: 'features',
      title: 'Tidy',
      groups: [
        { name: 'Field', ids: [fid('pr-0001-aa', 'F2'), fid('pr-0001-aa', 'F3')], reason: 'Keep in Field' },
        { name: 'Drawer', ids: [fid('pr-0001-aa', 'F1'), fid('pr-0001-aa', 'F4'), fid('pr-0001-aa', 'F5'), fid('pr-0001-aa', 'F6')], reason: 'Move F1' },
        { name: 'Settings', ids: [fid('pr-0002-bb', 'F1'), fid('pr-0002-bb', 'F2'), fid('pr-0002-bb', 'F3'), fid('pr-0002-bb', 'F4'), fid('pr-0002-bb', 'F5'), fid('pr-0002-bb', 'F6')], reason: 'One section' },
      ],
    })
    const noop = () => {}
    const html = renderToString(
      <PlanningView
        data={data}
        sections={sections}
        shown="all"
        onShow={noop}
        drafts={{ values: {}, set: noop }}
        onOpenTask={noop}
        onMergeSection={async () => null}
        onSort={noop}
        sortLens={store.get().screen.lens.features}
        onCloseSort={noop}
        onApplySortChip={async () => null}
        undoSortLabel="F1 move"
        onUndoSort={async () => null}
      />,
    )
    const said = words(html)
    expect(said).toContain('Sort')
    expect(said).toContain('Near-duplicate sections: Settings, Setting')
    expect(said).toContain('Merge into Settings')
    expect(said).toContain('Merge into Setting')
    expect(said).toContain('Tidy')
    expect(said).toContain('Move F1')
    expect(said).toContain('F1 Column layout: Field → Drawer')
    expect(said).toContain('Setting → Settings')
    expect(said).toContain('Undo F1 move')
    expect(SORT_REQUEST).toContain('show_groups')
    expect(SORT_REQUEST).toContain('features')
  })
})

describe('regression fixes for Sort', () => {
  test('r1-A-1: switching boards hides the previous board Sort lens even before tasks_scoped fires', async () => {
    const { data, sections } = await twelveFeatureWorld()
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(data.corpus) })
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b-alpha\nnull' })
    callTool(store, data.corpus, 'show_groups', {
      surface: 'features',
      title: 'Alpha sort',
      groups: [{ name: 'Field', ids: [fid('pr-0001-aa', 'F1')], reason: 'Alpha only' }],
    })
    expect(featuresLensOf(store.get(), 'b-alpha')?.title).toBe('Alpha sort')
    expect(featuresLensOf(store.get(), 'b-beta')).toBeNull()
    expect(featuresLensOf(store.get(), null)).toBeNull()

    const noop = () => {}
    const alphaHtml = renderToString(
      <PlanningView
        data={data}
        sections={sections}
        shown="all"
        onShow={noop}
        drafts={{ values: {}, set: noop }}
        onOpenTask={noop}
        sortLens={featuresLensOf(store.get(), 'b-alpha')}
      />,
    )
    expect(words(alphaHtml)).toContain('Alpha sort')

    const betaHtml = renderToString(
      <PlanningView
        data={data}
        sections={sections}
        shown="all"
        onShow={noop}
        drafts={{ values: {}, set: noop }}
        onOpenTask={noop}
        sortLens={featuresLensOf(store.get(), 'b-beta')}
      />,
    )
    expect(words(betaHtml)).not.toContain('Alpha sort')
    expect(words(betaHtml)).not.toContain('Sort suggestions')

    store.dispatch({ type: 'user/tasks_scoped', scope: 'b-beta\nnull' })
    expect(store.get().screen.lens.features).toBeNull()
    expect(featuresLensOf(store.get(), 'b-alpha')).toBeNull()
  })

  test('r1-A-2: undoWritesForMove checks proposal body headings instead of only feature entries', async () => {
    const { data } = await twelveFeatureWorld()
    const bodyWithEmpty = '## Features\n\n### Field\n- **F1 A**: a\n- **F2 B**: b\n\n### Empty\n\n### Unsorted\n'
    const bodyWithoutUnsortedHeading = '## Features\n\n- **F0 Top**: top\n\n### Field\n- **F1 A**: a\n'
    expect(hasSectionHeading(bodyWithEmpty, 'Empty')).toBe(true)
    expect(hasSectionHeading(bodyWithEmpty, '')).toBe(true)
    expect(hasSectionHeading(bodyWithoutUnsortedHeading, '')).toBe(false)
    expect(nextSectionHeadingAfter('## Features\n\n### Setting\n- **F1 A**: a\n\n### Settings\n- **F2 B**: b\n', 'Setting')).toBe('Settings')

    const toEmpty = {
      id: 'move:plan:pr-0001-aa#F1->empty',
      kind: 'move' as const,
      op: 'moveFeature' as const,
      featureId: 'plan:pr-0001-aa#F1',
      proposalKey: 'plan:pr-0001-aa',
      shortFeatureId: 'F1',
      title: 'Column layout',
      from: 'Field',
      fromSection: 'Field',
      to: 'Empty',
      section: 'Empty',
      reason: 'move to empty',
    }
    expect(undoWritesForMove(toEmpty, data, bodyWithEmpty)).toEqual([
      { op: 'moveFeature', id: 'plan:pr-0001-aa', args: { feature: 'F1', section: 'Field', before: 'F2' } },
    ])
    expect(undoWritesForMove({ ...toEmpty, to: 'Unsorted', section: '' }, data, bodyWithEmpty)).toEqual([
      { op: 'moveFeature', id: 'plan:pr-0001-aa', args: { feature: 'F1', section: 'Field', before: 'F2' } },
    ])
    expect(undoWritesForMove({ ...toEmpty, to: 'Unsorted', section: '' }, data, bodyWithoutUnsortedHeading)).toEqual([
      {
        op: 'moveFeature',
        id: 'plan:pr-0001-aa',
        args: { feature: 'F1', section: 'Field', before: 'F2', pruneEmpty: true },
      },
    ])
  })

  test('r1-A-3: undoWritesForSectionChip restores onlyFrom via scoped renameSection and both via moveFeature', async () => {
    const world = new TasksWorld()
    world.sources = [PLAN]
    world.collections = [{ id: EPIC, title: 'Sort fixture', groups: [], path: 'epics/ep-001-aa/epic.md' }]
    world.listing = [
      task(EPIC, 'Sort fixture', 'active', 'active', { kind: 'epic' }),
      task('plan:pr-0001-aa', 'Only from', 'draft', 'active', {
        collections: [EPIC],
        kind: 'proposal',
        features: [feat('F1', 'Setting', 'Only in from'), feat('F2', 'Other', 'Other item')],
      }),
      task('plan:pr-0002-bb', 'Only to', 'draft', 'active', {
        collections: [EPIC],
        kind: 'proposal',
        features: [feat('F1', 'Settings', 'Only in to')],
      }),
      task('plan:pr-0003-cc', 'Both sections', 'draft', 'active', {
        collections: [EPIC],
        kind: 'proposal',
        features: [
          feat('F1', 'Setting', 'First in from'),
          feat('F2', 'Setting', 'Second in from'),
          feat('F3', 'Settings', 'In to'),
        ],
      }),
    ]
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const bodies = new Map<string, string | null>([
      ['plan:pr-0001-aa', '## Features\n\n### Setting\n- **F1 Only in from**: a\n\n### Other\n- **F2 Other item**: b\n'],
      ['plan:pr-0003-cc', '## Features\n\n### Setting\n- **F1 First in from**: a\n- **F2 Second in from**: b\n\n### Settings\n- **F3 In to**: c\n'],
    ])
    const chip = {
      id: 'merge:Setting->Settings',
      kind: 'merge' as const,
      op: 'renameSection' as const,
      from: 'Setting',
      to: 'Settings',
      source: 'plan',
      featureIds: [fid('pr-0001-aa', 'F1'), fid('pr-0003-cc', 'F1'), fid('pr-0003-cc', 'F2')],
      reason: 'Merge near-duplicates',
    }
    expect(undoWritesForSectionChip(chip, data, bodies)).toEqual([
      {
        op: 'renameSection',
        source: 'plan',
        args: { from: 'Settings', to: 'Setting', ids: ['pr-0001-aa'] },
      },
      {
        op: 'moveFeature',
        id: 'plan:pr-0003-cc',
        args: { feature: 'F2', section: 'Setting', beforeSection: 'Settings' },
      },
      {
        op: 'moveFeature',
        id: 'plan:pr-0003-cc',
        args: { feature: 'F1', section: 'Setting', before: 'F2' },
      },
    ])
  })

  test('r1-A-4: query(subject: "features") deduplicates collided proposal keys and paginates cleanly', async () => {
    const collided = [
      task('plan:pr-0001-aa', 'Proposal Copy 1', 'draft', 'active', {
        kind: 'proposal',
        features: [feat('F1', 'Field', 'One'), feat('F2', 'Field', 'Two')],
      }),
      task('plan:pr-0001-aa', 'Proposal Copy 2', 'draft', 'active', {
        kind: 'proposal',
        features: [feat('F1', 'Field', 'One'), feat('F2', 'Field', 'Two')],
      }),
      task('plan:pr-0002-bb', 'Proposal Two', 'draft', 'active', {
        kind: 'proposal',
        features: [feat('F1', 'Drawer', 'Three')],
      }),
    ]
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(collided) })

    const seen: string[] = []
    let cursor: string | undefined
    for (let page = 0; page < 5; page++) {
      const reply = callTool(store, collided, 'query', {
        subject: 'features',
        limit: 1,
        ...(cursor === undefined ? {} : { cursor }),
      })
      expect(reply.isError).toBe(false)
      const body = JSON.parse(reply.content[0]!.text) as {
        total: number
        more: number
        next_cursor?: string
        rows: Array<{ id: string }>
      }
      expect(body.total).toBe(3)
      seen.push(...body.rows.map((row) => row.id))
      if (body.more === 0) {
        expect(body.next_cursor).toBeUndefined()
        break
      }
      cursor = body.next_cursor
    }
    expect(seen).toEqual([fid('pr-0001-aa', 'F1'), fid('pr-0001-aa', 'F2'), fid('pr-0002-bb', 'F1')])
  })
})
