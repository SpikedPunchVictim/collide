// Snapshots on the window's side (ts-0204-ea; 0.11, A view and a lens are two things; note 51 of the board mock): a
// lens kept under a name as a personal file, listed in the view menu and opened again. The daemon keeps the files
// (`task.save_snapshot` and its three); this is the wire form of a lens, the name check that says what to change before
// a call is made, and the reads and writes as plain functions over the owner.
//
// What a file holds is the agent's words, so a lens read back is cleaned and cut again as text, whatever the file says.
import { sourceWords, timeWords } from '../ask/chip.ts'
import type { OwnerClient } from '../owner/client.ts'
import type { TaskSaveSnapshotParamsInput, TaskSnapshotsResultOutput } from '../owner/generated.ts'
import type { ActionSource, Lens } from '../ui/index.ts'
import { MAX_NAME, MAX_REASON, MAX_TITLE, cleanText } from '../ui/validate.ts'

export type SnapshotEntry = TaskSnapshotsResultOutput['snapshots'][number]
type Wire = TaskSaveSnapshotParamsInput['lens']

/** A snapshot's name is a file name, so it is 1 to 64 characters and `/`, `\`, `.`, `..`, a leading dot and control
 * characters are refused (`host/src/snapshots.rs` checks the same, whatever a client sends). */
const LONGEST_NAME = 64
const MAX_WORD = 200

/** What to change in a name, in plain words, or null when it can name a snapshot. */
export function snapshotNameProblem(typed: string): string | null {
  const name = typed.trim()
  if (name === '') return 'The snapshot needs a name: type a word or two for it.'
  if (Array.from(name).length > LONGEST_NAME) return `Use ${LONGEST_NAME} or fewer characters for the name.`
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f]/.test(name)) {
    return 'The name has a control character, a tab or a line break for one: leave it out.'
  }
  if (/[/\\]/.test(name)) return 'The name has a `/` or a `\\`, which a file name cannot hold: leave it out.'
  if (name === '.' || name === '..') return `\`${name}\` cannot name a snapshot: use another name.`
  if (name.startsWith('.')) return 'The name starts with a dot, which would hide the file: start it with a letter.'
  return null
}

/** The lens as the daemon keeps it: the groups, the agent's reasons, `rest`, who made it and when. No task. */
export function snapshotOfLens(lens: Lens): Wire {
  const source: Wire['source'] =
    lens.source.kind === 'external'
      ? { kind: 'external' }
      : { kind: 'agent', agent: lens.source.agent, model: lens.source.model }
  return {
    title: lens.title,
    groups: lens.groups.map((group) => ({ name: group.name, ids: [...group.ids], reason: group.reason })),
    rest: lens.rest,
    source,
    at: lens.at,
  }
}

/** A lens read from a file: every word of it cleaned and cut to 0.9's caps as plain text. */
export function lensOfSnapshot(wire: Wire): Lens {
  const source: ActionSource =
    wire.source.kind === 'external'
      ? { kind: 'external' }
      : { kind: 'agent', agent: cleanText(wire.source.agent, MAX_WORD), model: cleanText(wire.source.model, MAX_WORD) }
  return {
    title: cleanText(wire.title, MAX_TITLE),
    groups: wire.groups.map((group) => ({
      name: cleanText(group.name, MAX_NAME),
      ids: [...group.ids],
      reason: cleanText(group.reason, MAX_REASON),
    })),
    rest: wire.rest,
    source,
    at: wire.at,
  }
}

/** Writes the lens as the person's snapshot `name` and gives the file. A refusal is the daemon's words. */
export async function saveSnapshot(
  owner: OwnerClient,
  boardId: string,
  typed: string,
  lens: Lens,
  overwrite: boolean,
): Promise<string> {
  const problem = snapshotNameProblem(typed)
  if (problem !== null) throw new Error(problem)
  const { path } = await owner.rpc('task.save_snapshot', {
    board: boardId,
    name: typed.trim(),
    lens: snapshotOfLens(lens),
    ...(overwrite ? { overwrite } : {}),
  })
  return path
}

/** The person's snapshots of the board, newest first, and a sentence for each file that is not one. */
export async function loadSnapshots(owner: OwnerClient, boardId: string) {
  const { snapshots, problems } = await owner.rpc('task.snapshots', { board: boardId })
  return { snapshots, problems: problems ?? [] }
}

/** A snapshot as it was saved: its lens, and the time it was saved as an ISO time. */
export async function openSnapshot(owner: OwnerClient, boardId: string, name: string) {
  const opened = await owner.rpc('task.snapshot', { board: boardId, name })
  return { name: opened.name, lens: lensOfSnapshot(opened.lens), savedAt: new Date(opened.saved_at_ms).toISOString() }
}

export async function deleteSnapshot(owner: OwnerClient, boardId: string, name: string): Promise<void> {
  await owner.rpc('task.delete_snapshot', { board: boardId, name })
}

/** What the menu says under a snapshot's name: that it is a lens, when it was saved and who made it. */
export function snapshotLine(entry: SnapshotEntry): string {
  return `a lens · saved ${timeWords(new Date(entry.saved_at_ms).toISOString())} · by ${sourceWords(entry.source)}`
}

/** A name for the box to start with: the agent's title made a file name, so Save works at once. */
export function suggestedSnapshotName(title: string): string {
  const named = cleanText(title.replace(/[/\\]/g, '-').replace(/^\.+/, ''), LONGEST_NAME)
  return named === '' ? 'Lens' : named
}
