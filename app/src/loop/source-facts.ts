// What the Queue's card of a source that could not be checked says beyond the item (ts-0289-fe; mock note 100): which
// pack provides the source, and how many of the board's tasks are from it, which stay on the board as of the last
// check. The card of a status the board does not map reads the same two facts, and counts the source's tasks that have
// the status (ts-0300-rw). The item names the source and the board in its id; both facts are read from the board's own
// listing, so the app names nothing of its own. A listing that cannot be read leaves both unknown, and the card says
// less.
import type { OwnerClient } from '../owner/client.ts'
import { sourceOf } from '../tasks/model.ts'
import type { QueueItem } from './types.ts'

export interface SourceFacts {
  /** The pack that provides the source, or null when the listing did not say. */
  readonly pack: string | null
  /** How many tasks of the source are on the board, or null when the listing could not be read. */
  readonly kept: number | null
}

export const NO_SOURCE_FACTS: SourceFacts = { pack: null, kept: null }

const PREFIX = 'source-check:'

/** The board of a source-check item: its id is `source-check:{board}:{source}`. */
export function boardOfSourceCheck(item: QueueItem): string | null {
  if (item.kind !== 'source_check' || item.source == null || !item.id.startsWith(PREFIX)) return null
  const rest = item.id.slice(PREFIX.length)
  const suffix = `:${item.source}`
  return rest.endsWith(suffix) ? rest.slice(0, -suffix.length) : null
}

const STATUS_PREFIX = 'status-check:'

/** The board of a status-check item: its id is `status-check:{board}:{source}:{status}`. */
export function boardOfStatusCheck(item: QueueItem): string | null {
  if (item.kind !== 'status_check' || item.source == null || item.status == null) return null
  if (!item.id.startsWith(STATUS_PREFIX)) return null
  const rest = item.id.slice(STATUS_PREFIX.length)
  const suffix = `:${item.source}:${item.status}`
  return rest.endsWith(suffix) ? rest.slice(0, -suffix.length) : null
}

const QUESTIONS_KEEP_PREFIX = 'questions-keep:'

/** The board of a questions-keep item: its id is `questions-keep:{board}:{source}`. */
export function boardOfQuestionsKeep(item: QueueItem): string | null {
  if (item.kind !== 'questions_keep' || item.source == null || !item.id.startsWith(QUESTIONS_KEEP_PREFIX)) return null
  const rest = item.id.slice(QUESTIONS_KEEP_PREFIX.length)
  const suffix = `:${item.source}`
  return rest.endsWith(suffix) ? rest.slice(0, -suffix.length) : null
}

/** The facts of every source-check and status-check item in the Queue, by item id. A Queue with none reads nothing. */
export async function readSourceFacts(
  owner: OwnerClient,
  items: readonly QueueItem[],
): Promise<Readonly<Record<string, SourceFacts>>> {
  const cards = items.flatMap((item) => {
    const board = boardOfSourceCheck(item) ?? boardOfStatusCheck(item)
    return board === null ? [] : [{ item, board, source: item.source ?? '' }]
  })
  const boards = [...new Set(cards.map((card) => card.board))]
  const listings = new Map<string, Awaited<ReturnType<typeof listBoard>> | null>()
  for (const board of boards) {
    try {
      listings.set(board, await listBoard(owner, board))
    } catch {
      // Unread facts are an extra: the card still says what the item says.
      listings.set(board, null)
    }
  }
  const facts: Record<string, SourceFacts> = {}
  for (const { item, board, source } of cards) {
    const listing = listings.get(board) ?? null
    facts[item.id] =
      listing === null
        ? NO_SOURCE_FACTS
        : {
            pack: listing.sources.find((each) => each.name === source)?.pack ?? null,
            kept: listing.tasks.filter(
              (task) => sourceOf(task.key) === source && (item.kind !== 'status_check' || task.status === item.status),
            ).length,
          }
  }
  return facts
}

/** The sources of a board and its tasks (key and status), every page. An epic is a collection, so it is not counted. */
async function listBoard(owner: OwnerClient, board: string) {
  const first = await owner.rpc('task.list', { board })
  const tasks = first.tasks.map((task) => ({ key: task.key, status: task.state.status }))
  let cursor = first.next_cursor
  while (cursor !== undefined && cursor !== null) {
    const page = await owner.rpc('task.list', { board, cursor })
    tasks.push(...page.tasks.map((task) => ({ key: task.key, status: task.state.status })))
    cursor = page.next_cursor
  }
  const collections = new Set(first.collections.map((collection) => collection.id))
  return { sources: first.sources, tasks: tasks.filter((task) => !collections.has(task.key)) }
}
