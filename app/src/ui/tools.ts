// The five tools of 0.11, as the agent sees them: a name, a description, the JSON Schema of the input and, for the one
// tool that changes nothing on screen, `readOnlyHint`. The shell lists them from a manifest that
// `scripts/gen-ui-tools.ts` writes from this file (`app/src-tauri/ui-tools-manifest.json`), so a client can list the
// tools with the window closed, and a test fails when the committed file is not this one.
//
// No tool launches, accepts, edits or deletes (0.11). The text here is what an agent reads, so it is short and says
// what to do. Every line stays under 100 characters, so the generated JSON keeps to its width.
import type { ToolManifestOutput } from '../owner/generated.ts'
import {
  BUILT_GROUPS_SURFACES,
  BUILT_HIGHLIGHT_SURFACES,
  BUILT_SUBJECTS,
  BUILT_SURFACES,
  BUILT_VIEW_SURFACES,
  GROUP_BYS,
  TASKS_SORT_KEYS,
  TRACKS_SORT_KEYS,
  type ToolName,
} from './state.ts'
import { RUN_QUERY_FIELDS } from './tracks.ts'
import { QUERY_FIELDS } from './validate.ts'

type Definition = ToolManifestOutput[number]

const strings = (description: string) => ({ type: 'array', items: { type: 'string' }, description })

/** Filter object for `query` and `set_view`. Keys depend on the subject or surface (0.11). */
const FILTER = {
  type: 'object',
  description: 'Each part present narrows. {} clears. Tasks or runs keys depending on target.',
  properties: {
    epic: strings('Tasks: epic ids.'),
    status: strings('Tasks: source status names. Runs: run states.'),
    label: strings('Tasks: labels. Any match stays.'),
    source: strings('Tasks: source names.'),
    text: { type: 'string', description: 'Tasks: words in the title or id.' },
    task: strings('Runs: task ids.'),
    workflow: strings('Runs: workflow names.'),
    ids: strings('Task or run ids. Only these stay.'),
  },
  additionalProperties: false,
}

const SURFACE = { type: 'string', enum: [...BUILT_VIEW_SURFACES], description: 'The surface to change.' }
const GROUPS_SURFACE = { type: 'string', enum: [...BUILT_GROUPS_SURFACES], description: 'The surface to group.' }
const HIGHLIGHT_SURFACE = { type: 'string', enum: [...BUILT_HIGHLIGHT_SURFACES], description: 'The surface to mark.' }
const ALL_QUERY_FIELDS = [...new Set([...QUERY_FIELDS, ...RUN_QUERY_FIELDS])]

const query: Definition = {
  name: 'query',
  description: 'Read tasks, runs or features the window holds. Changes nothing. Call before naming ids.',
  inputSchema: {
    type: 'object',
    properties: {
      subject: { type: 'string', enum: [...BUILT_SUBJECTS], description: 'What to read.' },
      filter: FILTER,
      fields: {
        type: 'array',
        items: { type: 'string', enum: ALL_QUERY_FIELDS },
        description: 'Keys to return. id is always there. body needs task filter.ids, 20 at most.',
      },
      limit: { type: 'integer', minimum: 1, maximum: 500, description: 'Rows to return. Default 100.' },
      cursor: { type: 'string', description: 'next_cursor of the last page, same filter.' },
    },
    required: ['subject'],
    additionalProperties: false,
  },
  annotations: { readOnlyHint: true },
}

const setView: Definition = {
  name: 'set_view',
  description:
    'Set filter, sort, columns (tasks) or window (tracks). A person can undo it.',
  inputSchema: {
    type: 'object',
    properties: {
      surface: SURFACE,
      title: { type: 'string', description: 'A short name for what you show.' },
      reason: { type: 'string', description: 'Why, in a sentence.' },
      filter: FILTER,
      sort: {
        type: 'object',
        properties: {
          by: {
            type: 'string',
            description: `Tasks: ${TASKS_SORT_KEYS.join('/')}. Tracks: ${TRACKS_SORT_KEYS.join('/')}/phase:<name>.`,
          },
          dir: { type: 'string', enum: ['asc', 'desc'], description: 'Direction.' },
        },
        required: ['by', 'dir'],
        additionalProperties: false,
      },
      group_by: {
        type: 'string',
        enum: [...GROUP_BYS],
        description: 'Tasks columns. The Columns menu also has Auto, which only a person picks.',
      },
      window: {
        type: 'object',
        description: 'Tracks local clock window as HH:MM (matches started in query runs).',
        properties: {
          from: { type: 'string', description: 'Start time as local HH:MM.' },
          to: { type: 'string', description: 'End time as local HH:MM.' },
        },
        required: ['from', 'to'],
        additionalProperties: false,
      },
    },
    required: ['surface', 'title'],
    additionalProperties: false,
  },
}

const showGroups: Definition = {
  name: 'show_groups',
  description: 'Draw a lens on tasks, tracks or features: groups of ids with reasons. One group per id.',
  inputSchema: {
    type: 'object',
    properties: {
      surface: GROUPS_SURFACE,
      title: { type: 'string', description: 'A short name for the lens.' },
      groups: {
        type: 'array',
        minItems: 1,
        maxItems: 12,
        description: '1 to 12 groups.',
        items: {
          type: 'object',
          properties: {
            name: { type: 'string', description: 'The group name.' },
            ids: strings('Ids of that surface, at least one.'),
            reason: { type: 'string', description: 'Why these belong together.' },
          },
          required: ['name', 'ids', 'reason'],
          additionalProperties: false,
        },
      },
      rest: { type: 'string', enum: ['dim', 'hide'], description: 'What happens to the rest. Default dim.' },
    },
    required: ['surface', 'title', 'groups'],
    additionalProperties: false,
  },
}

const highlight: Definition = {
  name: 'highlight',
  description: 'Mark tasks, runs or queue items without filtering anything out.',
  inputSchema: {
    type: 'object',
    properties: {
      surface: HIGHLIGHT_SURFACE,
      ids: strings('Ids to mark.'),
      note: { type: 'string', description: 'A note shown with the marks.' },
      title: { type: 'string', description: 'A short name for the marks.' },
    },
    required: ['surface', 'ids'],
    additionalProperties: false,
  },
}

const open: Definition = {
  name: 'open',
  description: 'Show a surface, and one item on it.',
  inputSchema: {
    type: 'object',
    properties: {
      surface: { type: 'string', enum: [...BUILT_SURFACES], description: 'The surface to show.' },
      id: { type: 'string', description: 'A task, run, queue item or experiment id.' },
    },
    required: ['surface'],
    additionalProperties: false,
  },
}

/** The tools in the order the manifest lists them. */
export const TOOLS: ToolManifestOutput = [query, setView, showGroups, highlight, open]

/** The names of the tools, as `ToolName`s. A test keeps this and `ToolName` equal. */
export const TOOL_NAMES: readonly ToolName[] = TOOLS.map((tool) => tool.name as ToolName)

/** The manifest's text: the JSON the shell embeds, with a line break at the end. */
export function manifestText(): string {
  return `${JSON.stringify(TOOLS, null, 2)}\n`
}
