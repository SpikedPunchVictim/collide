// What the Queue's card of a source that could not be checked says beyond the item (ts-0289-fe; mock note 100): which
// pack provides the source, and how many of the board's tasks are from it, which stay on the board as of the last
// check. The item names the source and the board in its id; both facts are read from the board's own listing, so the
// app names nothing of its own. A listing that cannot be read leaves both unknown, and the card says less.
import type { OwnerClient } from '../owner/client.ts'
import { sourceOf } from '../field/model.ts'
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

/** The facts of every source-check item in the Queue, by item id. A Queue with none reads nothing. */
export async function readSourceFacts(
  owner: OwnerClient,
  items: readonly QueueItem[],
): Promise<Readonly<Record<string, SourceFacts>>> {
  const cards = items.flatMap((item) => {
    const board = boardOfSourceCheck(item)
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
            kept: listing.keys.filter((key) => sourceOf(key) === source).length,
          }
  }
  return facts
}

/** The sources of a board and the keys of its tasks, every page. An epic is a collection, so it is not counted. */
async function listBoard(owner: OwnerClient, board: string) {
  const first = await owner.rpc('task.list', { board })
  const keys = first.tasks.map((task) => task.key)
  let cursor = first.next_cursor
  while (cursor !== undefined && cursor !== null) {
    const page = await owner.rpc('task.list', { board, cursor })
    keys.push(...page.tasks.map((task) => task.key))
    cursor = page.next_cursor
  }
  const collections = new Set(first.collections.map((collection) => collection.id))
  return { sources: first.sources, keys: keys.filter((key) => !collections.has(key)) }
}
