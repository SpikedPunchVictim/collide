// The five tools of 0.11, as the agent sees them: a name, a description, the JSON Schema of the input and, for the one
// tool that changes nothing on screen, `readOnlyHint`. The shell lists them from a manifest that
// `scripts/gen-ui-tools.ts` writes from this file (`app/src-tauri/ui-tools-manifest.json`), so a client can list the
// tools with the window closed, and a test fails when the committed file is not this one.
//
// Only what the window has built is offered: the Tasks page, and the surfaces `open` can show. Tracks and runs are
// refused with the supported values listed (`BUILT_*` in `state.ts`) until Stage 9. No tool launches, accepts, edits or
// deletes (0.11). The text here is what an agent reads, so it is short and says what to do. Every line stays under 100
// characters, so the generated JSON keeps to its width.
import type { ToolManifestOutput } from '../owner/generated.ts'
import {
  BUILT_GROUPS_SURFACES,
  BUILT_SUBJECTS,
  BUILT_SURFACES,
  BUILT_VIEW_SURFACES,
  TASKS_SORT_KEYS,
  GROUP_BYS,
  type ToolName,
} from './state.ts'
import { QUERY_FIELDS } from './validate.ts'

type Definition = ToolManifestOutput[number]

const strings = (description: string) => ({ type: 'array', items: { type: 'string' }, description })

/** The Tasks page's filter: each part present narrows, and `{}` shows all (0.11). */
const TASKS_FILTER = {
  type: 'object',
  description: 'Each part present narrows. {} clears the filter.',
  properties: {
    epic: strings('Epic ids.'),
    status: strings("The source's own status names."),
    label: strings('Labels. A task with any of them stays.'),
    source: strings('Source names.'),
    text: { type: 'string', description: 'Words in the title or id.' },
    ids: strings('Task ids. Only these tasks stay.'),
  },
  additionalProperties: false,
}

const SURFACE = { type: 'string', enum: [...BUILT_VIEW_SURFACES], description: 'The surface to change.' }
const GROUPS_SURFACE = { type: 'string', enum: [...BUILT_GROUPS_SURFACES], description: 'The surface to group.' }

const query: Definition = {
  name: 'query',
  description: 'Read tasks or features the window holds. Changes nothing on screen. Call it before naming ids.',
  inputSchema: {
    type: 'object',
    properties: {
      subject: { type: 'string', enum: [...BUILT_SUBJECTS], description: 'What to read.' },
      filter: TASKS_FILTER,
      fields: {
        type: 'array',
        items: { type: 'string', enum: [...QUERY_FIELDS] },
        description: 'Keys of a row to return. id is always there. body needs filter.ids, 20 at most.',
      },
      limit: { type: 'integer', minimum: 1, maximum: 500, description: 'Rows to return. Default 100.' },
      cursor: { type: 'string', description: 'next_cursor of the last page, same filter. A page may end before limit.' },
    },
    required: ['subject'],
    additionalProperties: false,
  },
  annotations: { readOnlyHint: true },
}

const setView: Definition = {
  name: 'set_view',
  description:
    "Set the Tasks page's filter, sort or columns (as the Columns menu does). A person can undo it.",
  inputSchema: {
    type: 'object',
    properties: {
      surface: SURFACE,
      title: { type: 'string', description: 'A short name for what you show.' },
      reason: { type: 'string', description: 'Why, in a sentence.' },
      filter: TASKS_FILTER,
      sort: {
        type: 'object',
        properties: {
          by: { type: 'string', enum: [...TASKS_SORT_KEYS], description: 'What to sort by.' },
          dir: { type: 'string', enum: ['asc', 'desc'], description: 'Direction.' },
        },
        required: ['by', 'dir'],
        additionalProperties: false,
      },
      group_by: {
        type: 'string',
        enum: [...GROUP_BYS],
        description: 'What the columns are. The Columns menu has these and Auto, which only a person picks.',
      },
    },
    required: ['surface', 'title'],
    additionalProperties: false,
  },
}

const showGroups: Definition = {
  name: 'show_groups',
  description: 'Draw a lens on tasks or features: groups of ids, each with a reason. Each id is in one group only.',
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
            ids: strings('Task ids, at least one.'),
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
  description: 'Mark tasks on the Tasks page. Nothing is filtered out.',
  inputSchema: {
    type: 'object',
    properties: {
      surface: SURFACE,
      ids: strings('Task ids to mark.'),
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
      id: { type: 'string', description: 'A task id, for the Tasks page.' },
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
