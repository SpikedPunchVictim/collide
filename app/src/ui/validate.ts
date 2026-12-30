// Validation of an agent's tool input, before anything is applied (0.9: an agent's tool inputs are untrusted). The
// input is `unknown`; each parser gives back a typed value or an error that names the problem and says what to do.
// The rules here are the ones the window's live state decides: keys, surfaces, enumerations, sort keys, phase names,
// a clock window, the limits, and that every id is one the window has. The tool definitions that the agent sees are
// `tools.ts`, and the MCP request framing is `call.ts`.
import { type Filters, NO_FILTERS, celOf } from '../filters/model.ts'
import type { ActionError } from './actions.ts'
import {
  BUILT_GROUPS_SURFACES,
  BUILT_HIGHLIGHT_SURFACES,
  BUILT_SUBJECTS,
  BUILT_SURFACES,
  BUILT_VIEW_SURFACES,
  TASKS_SORT_KEYS,
  GROUP_BYS,
  GROUPS_SURFACES,
  HIGHLIGHT_SURFACES,
  QUERY_SUBJECTS,
  type ClockWindow,
  type Corpus,
  type TasksSortKey,
  type GroupBy,
  type GroupsSurface,
  type HighlightSurface,
  type LensGroup,
  type Sort,
  type SortDir,
  type SurfaceId,
  SURFACES,
  type ToolName,
  TRACKS_SORT_KEYS,
  type TracksFilter,
  type TracksSortKey,
  VIEW_SURFACES,
  type ViewSurface,
} from './state.ts'
import { RUN_QUERY_FIELDS, type RunQueryField } from './tracks.ts'

export type Parsed<T> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: ActionError }

/** The limits of 0.9: a call names at most 500 ids, a lens has 1 to 12 groups, and the agent's words are cut. */
export const MAX_IDS = 500
export const MIN_GROUPS = 1
export const MAX_GROUPS = 12
export const MAX_TITLE = 80
export const MAX_NAME = 60
export const MAX_REASON = 600
export const MAX_NOTE = 400
const MAX_FILTER_TEXT = 200
const MAX_FILTER_VALUES = 50
const MAX_WORD = 40
/** The longest CEL source a view may hold (0.9, a 1 KB source cap), which the daemon enforces on a filter too. */
export const MAX_CEL_BYTES = 1024
/** How many known values an error lists before it says how many more there are. */
const MAX_LISTED = 20
/** `query` returns this many rows when `limit` is left out (0.11), and at most `MAX_ROWS`. */
export const DEFAULT_ROWS = 100
export const MAX_ROWS = 500
/** The keys of a `query` row that `fields` may name (ts-0207-en). `id` is always there, so a page can be followed. */
export const QUERY_FIELDS = [
  'id',
  'title',
  'epic',
  'status',
  'labels',
  'source',
  'depends_on',
  'trusted',
  'body',
] as const
export type QueryField = (typeof QUERY_FIELDS)[number]

const CLOCK = /^([01]\d|2[0-3]):[0-5]\d$/

const fail = <T>(code: ActionError['code'], message: string): Parsed<T> => ({ ok: false, error: { code, message } })
const pass = <T>(value: T): Parsed<T> => ({ ok: true, value })

/** The agent's words as text: tabs and line breaks become a space, other control characters go, and it is cut. */
export function cleanText(raw: string, max: number): string {
  const text = raw.replace(/[\t\n\r]/g, ' ').replace(/[\u0000-\u001f\u007f-\u009f]/g, '')
  return Array.from(text.trim()).slice(0, max).join('').trim()
}

/**
 * The agent's words as markdown (ts-0234-md): `cleanText`, but a line break stays one (`\r\n` too), so a list or a code
 * block survives. Tabs become a space, other control characters go, and it is cut.
 */
export function cleanLines(raw: string, max: number): string {
  const text = raw
    .replace(/\r\n?/g, '\n')
    .replace(/\t/g, ' ')
    .replace(/[\u0000-\u0009\u000b-\u001f\u007f-\u009f]/g, '')
  return Array.from(text.trim()).slice(0, max).join('').trim()
}

/** A value of the agent's, made safe to echo in an error message. */
function shown(raw: unknown): string {
  return typeof raw === 'string' ? cleanText(raw, MAX_WORD) : typeof raw
}

function list(values: readonly string[]): string {
  return values.join(', ')
}

/** The values an error offers, cut when there are many, so a message stays short. */
function listed(values: readonly string[]): string {
  const words = values.slice(0, MAX_LISTED).map(shown)
  return values.length > MAX_LISTED ? `${list(words)} and ${values.length - MAX_LISTED} more` : list(words)
}

function plainObject(raw: unknown, what: string): Parsed<Record<string, unknown>> {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
    return fail('invalid_input', `${what} must be an object`)
  }
  return pass(raw as Record<string, unknown>)
}

function onlyKeys(object: Record<string, unknown>, tool: string, known: readonly string[]): ActionError | null {
  for (const key of Object.keys(object)) {
    if (!known.includes(key)) {
      return { code: 'invalid_input', message: `unknown key "${shown(key)}" for ${tool}; known: ${list(known)}` }
    }
  }
  return null
}

/** The input object of `tool`, with no key outside `known`. */
export function toolObject(raw: unknown, tool: ToolName, known: readonly string[]): Parsed<Record<string, unknown>> {
  const object = plainObject(raw, `the input of ${tool}`)
  if (!object.ok) return object
  const unknown = onlyKeys(object.value, tool, known)
  return unknown === null ? object : { ok: false, error: unknown }
}

/**
 * A surface of `known` that a tool may reach today (`built`). One that exists but is not built yet is refused with the
 * supported ones listed, as is one that does not exist (0.11).
 */
export function surfaceOf<S extends string>(
  raw: unknown,
  tool: ToolName,
  built: readonly S[],
  known: readonly S[],
): Parsed<S> {
  if (typeof raw === 'string' && (built as readonly string[]).includes(raw)) return pass(raw as S)
  if (typeof raw === 'string' && (known as readonly string[]).includes(raw)) {
    return fail('invalid_input', `surface "${raw}" is not one ${tool} takes: runs are on the Overview, which the person opens; supported: ${list(built)}`)
  }
  return fail('invalid_input', `unknown surface "${shown(raw)}" for ${tool}; supported: ${list(built)}`)
}

export const viewSurfaceOf = (raw: unknown, tool: ToolName) =>
  surfaceOf<ViewSurface>(raw, tool, BUILT_VIEW_SURFACES, VIEW_SURFACES)
export const groupsSurfaceOf = (raw: unknown, tool: ToolName) =>
  surfaceOf<GroupsSurface>(raw, tool, BUILT_GROUPS_SURFACES, GROUPS_SURFACES)
export const highlightSurfaceOf = (raw: unknown, tool: ToolName) =>
  surfaceOf<HighlightSurface>(raw, tool, BUILT_HIGHLIGHT_SURFACES, HIGHLIGHT_SURFACES)
export const anySurfaceOf = (raw: unknown, tool: ToolName) =>
  surfaceOf<SurfaceId>(raw, tool, BUILT_SURFACES, SURFACES)

/** Which ids a surface's items have: tasks on Tasks, runs on Tracks, queue items on Queue, features on Planning. */
export function idKindOf(surface: GroupsSurface): 'task' | 'run' | 'feature'
export function idKindOf(surface: HighlightSurface): 'task' | 'run' | 'queue'
export function idKindOf(surface: GroupsSurface | HighlightSurface): 'task' | 'run' | 'feature' | 'queue'
export function idKindOf(surface: GroupsSurface | HighlightSurface): 'task' | 'run' | 'feature' | 'queue' {
  if (surface === 'features') return 'feature'
  if (surface === 'queue') return 'queue'
  return surface === 'tasks' ? 'task' : 'run'
}

type KnownIdKind = 'task' | 'run' | 'feature' | 'queue' | 'run_task'

function knownIds(corpus: Corpus, kind: KnownIdKind): ReadonlySet<string> {
  if (kind === 'feature') return new Set(corpus.features)
  if (kind === 'queue') return new Set(corpus.queueItems)
  if (kind === 'run_task') return new Set([...corpus.tasks, ...corpus.runTasks])
  return new Set(kind === 'task' ? corpus.tasks : corpus.runs)
}

/** Rejects every id the window does not have, never repairing one to the nearest (0.9). */
function checkKnown(ids: readonly string[], kind: KnownIdKind, corpus: Corpus): ActionError | null {
  const known = knownIds(corpus, kind)
  const unknown = [...new Set(ids.filter((id) => !known.has(id)))]
  if (unknown.length === 0) return null
  const named = unknown.slice(0, 10).map(shown)
  const label = kind === 'queue' ? 'queue item' : kind === 'run_task' ? 'task' : kind
  const noun = unknown.length === 1 ? `${label} id` : `${label} ids`
  return {
    code: 'unknown_id',
    message: `unknown ${noun} ${list(named)}; nothing was shown. Call query for real ids.`,
  }
}

function stringList(raw: unknown, what: string, max: number): Parsed<string[]> {
  if (!Array.isArray(raw)) return fail('invalid_input', `${what} must be an array of strings`)
  if (raw.length > max) return fail('invalid_input', `${what} holds at most ${max} entries`)
  const out: string[] = []
  for (const entry of raw) {
    if (typeof entry !== 'string' || entry.trim() === '') {
      return fail('invalid_input', `${what} must hold only non-empty strings`)
    }
    out.push(entry)
  }
  return pass(out)
}

function parseIds(raw: unknown, what: string, kind: KnownIdKind, corpus: Corpus): Parsed<string[]> {
  if (Array.isArray(raw) && raw.length > MAX_IDS) {
    return fail('invalid_input', `${what} holds at most ${MAX_IDS} ids`)
  }
  const ids = stringList(raw, what, MAX_IDS)
  if (!ids.ok) return ids
  const unknown = checkKnown(ids.value, kind, corpus)
  return unknown === null ? pass([...new Set(ids.value)]) : { ok: false, error: unknown }
}

/** A list of ids of `kind`, at most 500, each one the window has. Repeats are dropped, in order. */
export function idsOf(
  raw: unknown,
  what: string,
  kind: 'task' | 'run' | 'feature' | 'queue',
  corpus: Corpus,
): Parsed<string[]> {
  return parseIds(raw, what, kind, corpus)
}

/** The filter keys of a surface, in the order a filter is built, so equal filters compare equal as text. */
const FILTER_KEYS = {
  tasks: ['epic', 'status', 'label', 'source', 'text', 'ids'],
  tracks: ['status', 'task', 'workflow', 'ids'],
} as const

/** Strings that must each be one the window knows, never repaired to the nearest (0.9). Repeats are dropped. */
function known(raw: unknown, what: string, noun: string, values: readonly string[]): Parsed<string[]> {
  const entries = stringList(raw, what, MAX_FILTER_VALUES)
  if (!entries.ok) return entries
  const unknown = entries.value.find((entry) => !values.includes(entry))
  if (unknown !== undefined) {
    const offered = values.length === 0 ? 'this board has none' : `known: ${listed(values)}`
    return fail('invalid_input', `unknown ${noun} "${shown(unknown)}"; ${offered}`)
  }
  return pass([...new Set(entries.value)])
}

/**
 * The Tasks page's filter, as the filter bar's choices (0.11, Chips): `epic`, `status`, `label` and `source` name
 * values the window has, `text` is a search and `ids` are task keys. Anything the bar's other groups hold is left
 * empty, since a filter is the whole of what the call asks for.
 */
function tasksFilterOf(raw: Record<string, unknown>, corpus: Corpus): Parsed<Filters> {
  let out: Filters = NO_FILTERS
  for (const key of FILTER_KEYS.tasks) {
    const value = raw[key]
    if (value === undefined) continue
    if (key === 'text') {
      if (typeof value !== 'string') return fail('invalid_input', 'filter text must be a string')
      out = { ...out, text: cleanText(value, MAX_FILTER_TEXT) }
      continue
    }
    const parsed =
      key === 'ids'
        ? idsOf(value, 'filter ids', 'task', corpus)
        : key === 'epic'
          ? known(value, 'filter epic', 'epic', corpus.epics)
          : key === 'status'
            ? known(value, 'filter status', 'status', corpus.statuses)
            : key === 'label'
              ? known(value, 'filter label', 'label', corpus.labels)
              : known(value, 'filter source', 'source', corpus.sources)
    if (!parsed.ok) return parsed
    const field = { epic: 'epics', status: 'statuses', label: 'labels', source: 'sources', ids: 'ids' }[key]
    out = { ...out, [field]: parsed.value }
  }
  return pass(out)
}

/** Refuses a Tasks filter whose expression is more than the daemon reads, with what to do about it. */
export function checkExpression(filter: Filters): ActionError | null {
  const bytes = new TextEncoder().encode(celOf(filter) ?? '').length
  if (bytes <= MAX_CEL_BYTES) return null
  return {
    code: 'invalid_input',
    message:
      `the filter is ${bytes} bytes as an expression and at most ${MAX_CEL_BYTES} are read; ` +
      'name fewer ids or values',
  }
}

export function filterOf(raw: unknown, surface: 'tasks', corpus: Corpus): Parsed<Filters>
export function filterOf(raw: unknown, surface: 'tracks', corpus: Corpus): Parsed<TracksFilter>
export function filterOf(raw: unknown, surface: ViewSurface, corpus: Corpus): Parsed<Filters | TracksFilter>
export function filterOf(raw: unknown, surface: ViewSurface, corpus: Corpus): Parsed<Filters | TracksFilter> {
  const object = plainObject(raw, 'filter')
  if (!object.ok) return object
  const keys: readonly string[] = FILTER_KEYS[surface]
  for (const key of Object.keys(object.value)) {
    if (!keys.includes(key)) {
      return fail('invalid_input', `unknown filter key "${shown(key)}"; known: ${list(keys)}`)
    }
  }
  if (surface === 'tasks') return tasksFilterOf(object.value, corpus)
  const out: Record<string, string[]> = {}
  for (const key of keys) {
    const value = object.value[key]
    if (value === undefined) continue
    const parsed =
      key === 'ids'
        ? idsOf(value, 'filter ids', 'run', corpus)
        : key === 'task'
          ? parseIds(value, 'filter task', 'run_task', corpus)
          : stringList(value, `filter ${key}`, MAX_FILTER_VALUES)
    if (!parsed.ok) return parsed
    out[key] = parsed.value.map((entry) => cleanText(entry, MAX_FILTER_TEXT))
  }
  return pass(out)
}

function dirOf(raw: unknown): Parsed<SortDir> {
  if (raw === 'asc' || raw === 'desc') return pass(raw)
  return fail('invalid_input', `sort dir must be one of: asc, desc`)
}

export function sortOf(raw: unknown, surface: 'tasks', corpus: Corpus): Parsed<Sort<TasksSortKey>>
export function sortOf(raw: unknown, surface: 'tracks', corpus: Corpus): Parsed<Sort<TracksSortKey>>
export function sortOf(raw: unknown, surface: ViewSurface, corpus: Corpus): Parsed<Sort<string>>
export function sortOf(raw: unknown, surface: ViewSurface, corpus: Corpus): Parsed<Sort<string>> {
  const object = plainObject(raw, 'sort')
  if (!object.ok) return object
  for (const key of Object.keys(object.value)) {
    if (key !== 'by' && key !== 'dir') return fail('invalid_input', `unknown key "${shown(key)}" for sort; known: by, dir`)
  }
  const dir = dirOf(object.value.dir)
  if (!dir.ok) return dir
  const by = object.value.by
  if (typeof by !== 'string') return fail('invalid_input', 'sort by must be a string')
  if (surface === 'tasks') {
    if ((TASKS_SORT_KEYS as readonly string[]).includes(by)) return pass({ by, dir: dir.value })
    return fail('invalid_input', `unknown sort key "${shown(by)}" for tasks; supported: ${list(TASKS_SORT_KEYS)}`)
  }
  if ((TRACKS_SORT_KEYS as readonly string[]).includes(by)) return pass({ by, dir: dir.value })
  if (by.startsWith('phase:')) {
    const phase = by.slice('phase:'.length)
    if (corpus.phases.includes(phase)) return pass({ by, dir: dir.value })
    const offered = corpus.phases.length === 0 ? 'this board has none' : `known: ${list(corpus.phases)}`
    return fail('invalid_input', `unknown sort phase "${shown(phase)}"; ${offered}`)
  }
  const supported = [...TRACKS_SORT_KEYS, 'phase:<name>']
  return fail('invalid_input', `unknown sort key "${shown(by)}" for tracks; supported: ${list(supported)}`)
}

/** A `query` that is valid: what to read, the filter it narrows by, the keys of a row, how many rows (0.11, 0.9). */
export type Query =
  | {
      readonly subject: 'tasks'
      readonly filter: Filters
      readonly limit: number
      /** The keys asked for, or null for every key but the body. */
      readonly fields: readonly QueryField[] | null
      /** The cursor of the page before, as the agent gave it; it is read by `page.ts`. Null for the first page. */
      readonly cursor: string | null
    }
  | {
      readonly subject: 'runs'
      readonly filter: TracksFilter
      readonly limit: number
      /** The keys asked for, or null for every run field. */
      readonly fields: readonly RunQueryField[] | null
      readonly cursor: string | null
    }
  | {
      readonly subject: 'features'
      readonly limit: number
      readonly cursor: string | null
    }

function fieldsOf<K extends string>(raw: unknown, knownFields: readonly K[]): Parsed<readonly K[] | null> {
  if (raw === undefined) return pass(null)
  if (!Array.isArray(raw) || raw.some((each) => typeof each !== 'string')) {
    return fail('invalid_input', 'fields must be a list of text')
  }
  const unknown = raw.find((each) => !(knownFields as readonly string[]).includes(each))
  if (unknown !== undefined) {
    return fail('invalid_input', `unknown field "${shown(unknown)}" for query; known: ${list(knownFields)}`)
  }
  return pass([...new Set(raw)] as K[])
}

/** The input of `query`, validated against the corpus the window holds. */
export function queryOf(raw: unknown, corpus: Corpus): Parsed<Query> {
  const input = toolObject(raw, 'query', ['subject', 'filter', 'fields', 'limit', 'cursor'])
  if (!input.ok) return input
  const { subject, filter, fields, limit, cursor } = input.value
  if (subject !== 'tasks' && subject !== 'runs' && subject !== 'features') {
    return fail(
      'invalid_input',
      `unknown subject "${shown(subject)}" for query; ` +
        `supported: ${list(BUILT_SUBJECTS)} (known: ${list(QUERY_SUBJECTS)})`,
    )
  }
  if (limit !== undefined && (!Number.isInteger(limit) || (limit as number) < 1 || (limit as number) > MAX_ROWS)) {
    return fail('invalid_input', `limit must be a whole number from 1 to ${MAX_ROWS}`)
  }
  if (cursor !== undefined && typeof cursor !== 'string') return fail('invalid_input', 'cursor must be text')
  if (subject === 'features') {
    if (filter !== undefined) {
      const object = plainObject(filter, 'filter')
      if (!object.ok) return object
      if (Object.keys(object.value).length > 0) {
        return fail('invalid_input', 'filter is not supported for subject "features"; pass {} or omit it')
      }
    }
    return pass({
      subject,
      limit: (limit as number | undefined) ?? DEFAULT_ROWS,
      cursor: (cursor as string | undefined) ?? null,
    })
  }
  if (subject === 'runs') {
    const parsed = filter === undefined ? pass<TracksFilter>({}) : filterOf(filter, 'tracks', corpus)
    if (!parsed.ok) return parsed
    const keys = fieldsOf(fields, RUN_QUERY_FIELDS)
    if (!keys.ok) return keys
    return pass({
      subject,
      filter: parsed.value,
      limit: (limit as number | undefined) ?? DEFAULT_ROWS,
      fields: keys.value,
      cursor: (cursor as string | undefined) ?? null,
    })
  }
  const parsed = filter === undefined ? pass(NO_FILTERS) : filterOf(filter, 'tasks', corpus)
  if (!parsed.ok) return parsed
  const keys = fieldsOf(fields, QUERY_FIELDS)
  if (!keys.ok) return keys
  return pass({
    subject,
    filter: parsed.value,
    limit: (limit as number | undefined) ?? DEFAULT_ROWS,
    fields: keys.value,
    cursor: (cursor as string | undefined) ?? null,
  })
}

export function groupByOf(raw: unknown): Parsed<GroupBy> {
  if (typeof raw === 'string' && (GROUP_BYS as readonly string[]).includes(raw)) return pass(raw as GroupBy)
  return fail('invalid_input', `unknown group_by "${shown(raw)}"; supported: ${list(GROUP_BYS)}`)
}

export function windowOf(raw: unknown): Parsed<ClockWindow> {
  const bad = () => fail<ClockWindow>('invalid_input', 'window must be {from, to}, two clock times as HH:MM')
  const object = plainObject(raw, 'window')
  if (!object.ok) return bad()
  const { from, to, ...rest } = object.value
  if (Object.keys(rest).length > 0) return bad()
  if (typeof from !== 'string' || typeof to !== 'string' || !CLOCK.test(from) || !CLOCK.test(to)) return bad()
  return pass({ from, to })
}

/** A required piece of the agent's words, cleaned and cut. */
export function wordsOf(raw: unknown, what: string, max: number): Parsed<string> {
  if (typeof raw !== 'string') return fail('invalid_input', `${what} is required and must be a string`)
  const text = cleanText(raw, max)
  return text === '' ? fail('invalid_input', `${what} must not be empty`) : pass(text)
}

/** An optional piece of the agent's words: absent is null, and one that cleans to nothing is null too. */
export function optionalWordsOf(raw: unknown, what: string, max: number): Parsed<string | null> {
  if (raw === undefined) return pass(null)
  if (typeof raw !== 'string') return fail('invalid_input', `${what} must be a string`)
  const text = cleanText(raw, max)
  return pass(text === '' ? null : text)
}

/** A lens's groups: 1 to 12, each with a name, at least one id and a reason, and an id in one group only. */
export function groupsOf(raw: unknown, kind: 'task' | 'run' | 'feature', corpus: Corpus): Parsed<LensGroup[]> {
  if (!Array.isArray(raw) || raw.length < MIN_GROUPS || raw.length > MAX_GROUPS) {
    return fail('invalid_input', `groups must be an array of ${MIN_GROUPS} to ${MAX_GROUPS} groups`)
  }
  const seen = new Set<string>()
  const groups: LensGroup[] = []
  let total = 0
  for (const entry of raw) {
    const object = plainObject(entry, 'a group')
    if (!object.ok) return object
    const unknown = onlyKeys(object.value, 'a group', ['name', 'ids', 'reason'])
    if (unknown !== null) return { ok: false, error: unknown }
    const name = wordsOf(object.value.name, 'a group name', MAX_NAME)
    if (!name.ok) return name
    const reason = wordsOf(object.value.reason, `the reason of group "${name.value}"`, MAX_REASON)
    if (!reason.ok) return reason
    const rawIds = object.value.ids
    if (!Array.isArray(rawIds) || rawIds.length === 0) {
      return fail('invalid_input', `group "${name.value}" needs at least one id`)
    }
    total += rawIds.length
    if (total > MAX_IDS) return fail('invalid_input', `a call names at most ${MAX_IDS} ids`)
    const ids = idsOf(rawIds, `the ids of group "${name.value}"`, kind, corpus)
    if (!ids.ok) return ids
    for (const id of rawIds as string[]) {
      if (seen.has(id)) {
        return fail('duplicate_id', `id ${shown(id)} is in more than one group; nothing was shown. Put each id in one group only.`)
      }
      seen.add(id)
    }
    groups.push({ name: name.value, ids: ids.value, reason: reason.value })
  }
  return pass(groups)
}
