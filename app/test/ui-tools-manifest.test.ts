import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { createUiStore } from '../src/ui/store.ts'
import { manifestText, TOOLS } from '../src/ui/tools.ts'
import { answerToolCall, corpusOf } from '../src/ui/call.ts'
import { LARDER_TASKS } from './support/larder.ts'

// The five tools of 0.11 and the manifest the shell lists them from (ts-0202-ab). `tools.ts` is the source; the JSON
// the shell embeds is generated from it by `pnpm gen:ui-tools`, and the stale check fails when the two differ.

const root = join(import.meta.dirname, '..', '..')
const read = (path: string) => readFileSync(join(root, path), 'utf8')
const MANIFEST = 'app/src-tauri/ui-tools-manifest.json'

interface Schema {
  readonly $defs: Record<
    string,
    { properties: Record<string, unknown>; required?: string[]; additionalProperties?: boolean }
  >
}
const schema = JSON.parse(read('schemas/output.json')) as Schema

/** What `ToolManifest`'s schema says of an entry, checked by hand: no validator is a dependency of the app. */
function problemsOf(entry: unknown, def: string): string[] {
  const rule = schema.$defs[def]
  if (rule === undefined || typeof entry !== 'object' || entry === null) return [`${def} is not an object`]
  const problems: string[] = []
  for (const key of Object.keys(entry)) {
    if (!(key in rule.properties)) problems.push(`${def} has the key ${key}, which its schema does not`)
  }
  for (const key of rule.required ?? []) {
    if (!(key in entry)) problems.push(`${def} lacks ${key}`)
  }
  return problems
}

describe('the five tool definitions', () => {
  test('are entries of ToolManifest: only its keys, all its required ones, an object inputSchema', () => {
    const problems = TOOLS.flatMap((tool) => [
      ...problemsOf(tool, 'ToolDefinition'),
      ...(tool.annotations == null ? [] : problemsOf(tool.annotations, 'ToolAnnotations')),
      ...(tool.name === '' ? [`a tool has an empty name`] : []),
      ...(tool.inputSchema.type === 'object' ? [] : [`${tool.name}: inputSchema.type is not object`]),
    ])
    expect(problems).toEqual([])
    expect(new Set(TOOLS.map((tool) => tool.name)).size).toBe(TOOLS.length)
  })

  test('name query, set_view, show_groups, highlight and open, and none launches, accepts, edits or deletes', () => {
    expect(TOOLS.map((tool) => tool.name)).toEqual(['query', 'set_view', 'show_groups', 'highlight', 'open'])
    const words = /launch|accept|edit|delete|remove|write|run\b/i
    expect(TOOLS.filter((tool) => words.test(tool.name))).toEqual([])
    const keys = TOOLS.flatMap((tool) => Object.keys((tool.inputSchema.properties ?? {}) as object))
    expect(keys.filter((key) => /path|file|command/i.test(key))).toEqual([])
  })

  test('mark only query read-only, so the shell does not count its calls against the cap', () => {
    const readOnly = TOOLS.filter((tool) => tool.annotations?.readOnlyHint === true).map((tool) => tool.name)
    expect(readOnly).toEqual(['query'])
  })

  test('offer Tasks, Tracks, Queue, Features and Experiments surfaces', () => {
    const surfaces = (name: string) => {
      const tool = TOOLS.find((each) => each.name === name)
      const properties = (tool?.inputSchema.properties ?? {}) as Record<string, { enum?: string[] }>
      return properties.surface?.enum
    }
    expect(surfaces('set_view')).toEqual(['tasks', 'tracks'])
    expect(surfaces('show_groups')).toEqual(['tasks', 'tracks', 'features'])
    expect(surfaces('highlight')).toEqual(['tasks', 'tracks', 'queue'])
    expect(surfaces('open')).toEqual(['tasks', 'tracks', 'queue', 'experiments'])
    const query = TOOLS.find((each) => each.name === 'query')
    const subject = (query?.inputSchema.properties as Record<string, { enum?: string[] }>).subject
    expect(subject?.enum).toEqual(['tasks', 'runs', 'features'])
  })

  test('offer every grouping the Tasks page draws, the epic, label and source among them', () => {
    const tool = TOOLS.find((each) => each.name === 'set_view')
    const groupBy = (tool?.inputSchema.properties as Record<string, { enum?: string[] }>).group_by
    expect(groupBy?.enum).toEqual(['status', 'category', 'epic', 'label', 'source'])
  })

  test('declare only the keys the reducer takes, so no property is refused as unknown', () => {
    const store = createUiStore()
    const ctx = { tasks: LARDER_TASKS, at: '2026-11-15T10:00:00Z' }
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(LARDER_TASKS) })
    for (const tool of TOOLS) {
      for (const key of Object.keys((tool.inputSchema.properties ?? {}) as object)) {
        const message = { method: 'tools/call', params: { name: tool.name, arguments: { [key]: 'x' } } }
        const reply = answerToolCall(store, { caller: 'external', message }, ctx)
        expect(reply.content[0]?.text, `${tool.name}.${key}`).not.toContain(`unknown key "${key}"`)
      }
    }
  })
})

describe('the committed manifest', () => {
  test('is what tools.ts writes now: run `pnpm gen:ui-tools` when this fails', () => {
    const why = 'app/src-tauri/ui-tools-manifest.json is stale; run `pnpm gen:ui-tools`'
    expect(read(MANIFEST), why).toBe(manifestText())
  })

  test('keeps every line to 120 columns', () => {
    const long = read(MANIFEST)
      .split('\n')
      .filter((line) => line.length > 120)
    expect(long).toEqual([])
  })
})
