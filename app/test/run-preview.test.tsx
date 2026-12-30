// Reducer and view tests for the run preview (ts-0385-hn; 0.11, 0.3):
// every shown line comes from `run.preview`, tested present and absent.
import { describe, expect, test } from 'vitest'
import { renderToString } from 'react-dom/server'
import type * as G from '../src/owner/generated.ts'
import { RunPreviewView } from '../src/runs/RunPreviewView.tsx'
import {
  INITIAL_RUN_PREVIEW_STATE,
  buildRunPreviewModel,
  reduceRunPreview,
} from '../src/runs/runPreview.ts'

const NOW = Date.UTC(2026, 11, 30, 12, 0, 0)

function minimalPreview(overrides: Partial<G.RunPreviewResultOutput> = {}): G.RunPreviewResultOutput {
  return {
    line: 'main',
    workflow: 'collide/quick',
    phases: [],
    implementations: {},
    tasks: [],
    launch: {},
    settings: [],
    user_hooks: [],
    badges: [],
    ...overrides,
  }
}

const FULL_VERSIONS: NonNullable<G.RunPreviewResultOutput['claude_versions']> = {
  agent: 'claude',
  in_use: '2.1.325',
  tested: { from: '2.1.323', through: '2.1.332' },
  in_tested_range: true,
  published: {
    latest: '2.1.330',
    stable: '2.1.311',
    fetched_ms: NOW - 60_000,
  },
}

describe('reduceRunPreview and buildRunPreviewModel', () => {
  test('transitions between loading, error, and ready states', () => {
    const failed = reduceRunPreview(INITIAL_RUN_PREVIEW_STATE, {
      type: 'failed',
      message: 'unknown workflow',
    })
    expect(failed).toEqual({ status: 'error', message: 'unknown workflow' })

    const raw = minimalPreview({ line: 'feature/x' })
    const ready = reduceRunPreview(failed, { type: 'loaded', result: raw, nowMs: NOW })
    expect(ready.status).toBe('ready')
    if (ready.status === 'ready') {
      expect(ready.raw).toBe(raw)
      expect(ready.model.line).toBe('feature/x')
    }

    expect(reduceRunPreview(ready, { type: 'loading' })).toEqual({ status: 'loading' })
  })

  test('maps implementations strictly from run.preview (present and absent)', () => {
    const absent = buildRunPreviewModel(minimalPreview(), NOW)
    expect(absent.implementations).toEqual([])

    const onlyWorkspace = buildRunPreviewModel(
      minimalPreview({ implementations: { workspace: 'builtin' } }),
      NOW,
    )
    expect(onlyWorkspace.implementations).toEqual([{ role: 'workspace', name: 'builtin' }])

    const both = buildRunPreviewModel(
      minimalPreview({
        implementations: { workspace: 'custom/ws', integrate: 'collide/merge-local' },
      }),
      NOW,
    )
    expect(both.implementations).toEqual([
      { role: 'workspace', name: 'custom/ws' },
      { role: 'integrate', name: 'collide/merge-local' },
    ])
  })

  test('maps accepted tasks and refused task reasons (present and absent)', () => {
    const absent = buildRunPreviewModel(minimalPreview(), NOW)
    expect(absent.tasks).toEqual([])

    const present = buildRunPreviewModel(
      minimalPreview({
        tasks: [
          { key: 'plan:ts-1', status: 'ready', accepted: true },
          { key: 'plan:ts-2', status: 'done', accepted: false, lacks: 'only a ready task can be started' },
          { key: 'plan:ts-3', status: 'ready', accepted: false },
        ],
      }),
      NOW,
    )
    expect(present.tasks).toEqual([
      { key: 'plan:ts-1', status: 'ready', accepted: true, reason: null },
      { key: 'plan:ts-2', status: 'done', accepted: false, reason: 'only a ready task can be started' },
      { key: 'plan:ts-3', status: 'ready', accepted: false, reason: null },
    ])
  })

  test('maps phases and start folders strictly from run.preview (present and absent)', () => {
    const absent = buildRunPreviewModel(minimalPreview(), NOW)
    expect(absent.phases).toEqual([])
    expect(absent.startFolders).toEqual([])

    const noStart = buildRunPreviewModel(
      minimalPreview({ phases: [{ name: 'build', kind: 'agent' }] }),
      NOW,
    )
    expect(noStart.phases).toEqual([{ name: 'build', kind: 'agent', start: null }])
    expect(noStart.startFolders).toEqual([])

    const withStart = buildRunPreviewModel(
      minimalPreview({
        phases: [
          { name: 'build', kind: 'agent', start: 'root' },
          { name: 'review', kind: 'agent', start: 'workspace' },
        ],
      }),
      NOW,
    )
    expect(withStart.startFolders).toEqual([
      { phase: 'build', folder: 'root' },
      { phase: 'review', folder: 'workspace' },
    ])
  })

  test('maps flagged user hooks (present and absent)', () => {
    const absent = buildRunPreviewModel(minimalPreview(), NOW)
    expect(absent.userHooks).toEqual([])

    const present = buildRunPreviewModel(
      minimalPreview({
        user_hooks: [
          { phase: 'build', name: 'PreToolUse:Bash', flags: ['can rewrite a tool call'] },
        ],
      }),
      NOW,
    )
    expect(present.userHooks).toEqual([
      { phase: 'build', name: 'PreToolUse:Bash', flags: ['can rewrite a tool call'] },
    ])
  })

  test('maps redirected model endpoint host (present and absent)', () => {
    expect(buildRunPreviewModel(minimalPreview(), NOW).modelEndpointHost).toBeNull()
    expect(
      buildRunPreviewModel(minimalPreview({ model_endpoint_host: 'gateway.example.com' }), NOW)
        .modelEndpointHost,
    ).toBe('gateway.example.com')
  })

  test('maps dev_pack and agent_work badges (present and absent)', () => {
    expect(buildRunPreviewModel(minimalPreview(), NOW).badges).toEqual([])
    expect(
      buildRunPreviewModel(minimalPreview({ badges: ['dev_pack', 'agent_work'] }), NOW).badges,
    ).toEqual([
      { id: 'dev_pack', label: 'dev pack' },
      { id: 'agent_work', label: 'agentWork' },
    ])
  })

  test('maps claude version chips (present, without published, and absent)', () => {
    expect(buildRunPreviewModel(minimalPreview(), NOW).claudeVersions).toBeNull()

    const both = buildRunPreviewModel(
      minimalPreview({ claude_versions: FULL_VERSIONS }),
      NOW,
    )
    expect(both.claudeVersions?.inUse.text).toBe('2.1.325')
    expect(both.claudeVersions?.published?.text).toBe('latest 2.1.330')

    const { published: _, ...withoutPublished } = FULL_VERSIONS
    const onlyInUse = buildRunPreviewModel(
      minimalPreview({ claude_versions: withoutPublished }),
      NOW,
    )
    expect(onlyInUse.claudeVersions?.inUse.text).toBe('2.1.325')
    expect(onlyInUse.claudeVersions?.published).toBeNull()
  })

  test('maps warnings (present and absent)', () => {
    expect(buildRunPreviewModel(minimalPreview(), NOW).warnings).toEqual([])
    expect(
      buildRunPreviewModel(minimalPreview({ warnings: ['starts at line root'] }), NOW).warnings,
    ).toEqual(['starts at line root'])
  })
})

describe('RunPreviewView', () => {
  test('renders loading and error states', () => {
    expect(renderToString(<RunPreviewView state={{ status: 'loading' }} />)).toContain(
      'Checking workflow preview…',
    )
    expect(
      renderToString(<RunPreviewView state={{ status: 'error', message: 'workflow missing' }} />),
    ).toContain('workflow missing')
  })

  test('omits every optional row when absent from run.preview', () => {
    const html = renderToString(
      <RunPreviewView
        state={reduceRunPreview(INITIAL_RUN_PREVIEW_STATE, {
          type: 'loaded',
          result: minimalPreview(),
          nowMs: NOW,
        })}
      />,
    )
    expect(html).toContain('Branch')
    expect(html).toContain('main')
    for (const label of [
      'Badges',
      'Phases',
      'Start folder',
      'Workspace',
      'Integrate',
      'Tasks',
      'User hooks',
      'Model endpoint',
      'Claude versions',
      'Preview warnings',
      'builtin',
    ]) {
      expect(html).not.toContain(label)
    }
  })

  test('renders every line when present in run.preview', () => {
    const html = renderToString(
      <RunPreviewView
        state={reduceRunPreview(INITIAL_RUN_PREVIEW_STATE, {
          type: 'loaded',
          result: minimalPreview({
            line: 'release/v1',
            phases: [
              { name: 'build', kind: 'agent', start: 'packages/web' },
              { name: 'review', kind: 'agent', start: 'workspace' },
            ],
            implementations: { workspace: 'builtin', integrate: 'collide/merge-local' },
            tasks: [
              { key: 'plan:ts-1', status: 'ready', accepted: true },
              { key: 'plan:ts-2', status: 'done', accepted: false, lacks: 'not ready' },
            ],
            user_hooks: [
              { phase: 'build', name: 'PreToolUse:Bash', flags: ['can rewrite a tool call'] },
            ],
            model_endpoint_host: 'gateway.example.com',
            badges: ['dev_pack', 'agent_work'],
            claude_versions: FULL_VERSIONS,
            warnings: ['starts at line root'],
          }),
          nowMs: NOW,
        })}
      />,
    )
    expect(html).toContain('release/v1')
    expect(html).toContain('Badges')
    expect(html).toContain('dev pack')
    expect(html).toContain('agentWork')
    expect(html).toContain('Phases')
    expect(html).toContain('build')
    expect(html).toContain('review')
    expect(html).toContain('Start folder')
    expect(html).toContain('build: packages/web')
    expect(html).toContain('review: workspace')
    expect(html).toContain('Workspace')
    expect(html).toContain('builtin')
    expect(html).toContain('Integrate')
    expect(html).toContain('collide/merge-local')
    expect(html).toContain('Tasks')
    expect(html).toContain('plan:ts-1')
    expect(html).toContain('accepted (ready)')
    expect(html).toContain('plan:ts-2')
    expect(html).toContain('refused: not ready')
    expect(html).toContain('User hooks')
    expect(html).toContain('PreToolUse:Bash')
    expect(html).toContain('can rewrite a tool call')
    expect(html).toContain('Model endpoint')
    expect(html).toContain('gateway.example.com')
    expect(html).toContain('Claude versions')
    expect(html).toContain('2.1.325')
    expect(html).toContain('latest 2.1.330')
    expect(html).toContain('starts at line root')
  })

  test('renders a single shared start folder without per-phase repetition', () => {
    const html = renderToString(
      <RunPreviewView
        state={reduceRunPreview(INITIAL_RUN_PREVIEW_STATE, {
          type: 'loaded',
          result: minimalPreview({
            phases: [
              { name: 'build', kind: 'agent', start: 'workspace' },
              { name: 'review', kind: 'agent', start: 'workspace' },
            ],
          }),
          nowMs: NOW,
        })}
      />,
    )
    expect(html).toContain('Start folder')
    expect(html).toContain('workspace')
    expect(html).not.toContain('build: workspace')
  })

  test('renders only in-use version chip when published is absent', () => {
    const { published: _, ...withoutPublished } = FULL_VERSIONS
    const html = renderToString(
      <RunPreviewView
        state={reduceRunPreview(INITIAL_RUN_PREVIEW_STATE, {
          type: 'loaded',
          result: minimalPreview({ claude_versions: withoutPublished }),
          nowMs: NOW,
        })}
      />,
    )
    expect(html).toContain('Claude versions')
    expect(html).toContain('2.1.325')
    expect(html).not.toContain('latest ')
  })

  test('marks in-use version chip when outside tested range', () => {
    const html = renderToString(
      <RunPreviewView
        state={reduceRunPreview(INITIAL_RUN_PREVIEW_STATE, {
          type: 'loaded',
          result: minimalPreview({
            claude_versions: {
              ...FULL_VERSIONS,
              in_use: '2.9.0',
              in_tested_range: false,
            },
          }),
          nowMs: NOW,
        })}
      />,
    )
    expect(html).toContain('2.9.0')
    expect(html).toContain('Outside the tested range')
  })
})
