import { randomInt } from 'node:crypto'
import { mkdir, readdir, stat } from 'node:fs/promises'
import { dirname, join, toNamespacedPath } from 'node:path'
import type { ApplyResultInput } from '@collide/pack-sdk'
import { replaceFile, syncDirectory } from './atomic.ts'
import { drawFreeId, IdSourceError, KIND_IDS, nextNumber, seededGenerator, takenIds } from './ids.ts'
import type { CreatableKind, IdHooks } from './ids.ts'
import { DEFAULT_LAYOUT, spikeDirOf } from './layout.ts'
import type { Layout } from './layout.ts'
import { ID_PATTERN, optionsProblem, QUESTION, RAISED_BY, readItem, stateOf, suggestProblem } from './item.ts'
import { closesFence, openingFence } from './features.ts'
import type { Fence } from './features.ts'
import { CONTROL, onlyKeys, refused } from './op-util.ts'
import { readItemFile } from './read-file.ts'
import { pathOf, readEpicFiles, toTask } from './scan.ts'
import type { RootName } from './scan.ts'

export const CREATE = 'create'

/** The values of `create`'s `root` argument: the shared root, or the user's private one (0.10, Planning sources). */
export const ROOT_NAMES: readonly RootName[] = ['shared', 'private']

/** The root a `create` writes to: the one it names, and the shared one when it names none. */
export const rootOfCreate = (args: Record<string, unknown>): RootName =>
  args.root === 'private' ? 'private' : 'shared'

export const TITLE_MAX = 200

const SLUG_WORDS = 6
const SLUG_WORD_MAX = 40
const EPIC_ID = /^ep-[0-9]{3,}-[a-z]{2}$/
const EPIC_FOLDER = /^(ep-[0-9]{3,}-[a-z]{2})(-.*)?$/
const ITEM_ID = new RegExp(ID_PATTERN)

/** The longest `run` a create writes: a run id is short, and the field is one line of the item. */
export const RUN_MAX = 200

/**
 * The slug of a title: its first six words, lower case, joined by hyphens, as the item files here are named. A word is
 * a run of letters and digits (a hyphen, a dot or an en dash ends one, an apostrophe does not), so "Collide's" is
 * `collides` and "S5–S8" is two words. A title with no such word has the slug `item`.
 */
export function slugOf(title: string): string {
  const words = title
    .toLowerCase()
    .replace(/['\u2019]/g, '')
    .split(/[^a-z0-9]+/)
    .filter((word) => word !== '')
    .slice(0, SLUG_WORDS)
    .map((word) => word.slice(0, SLUG_WORD_MAX))
  return words.length === 0 ? 'item' : words.join('-')
}

/** The problem with a `seed` argument, or null. The seed is any whole number. */
export function checkSeed(args: Record<string, unknown>): string | null {
  return args.seed === undefined || Number.isSafeInteger(args.seed) ? null : 'seed must be a whole number'
}

/** The generator for a `seed` argument: seeded when it is given, random (a fresh seed) when it is not. */
export function generatorFor(args: Record<string, unknown>, hooks: IdHooks): () => number {
  const seed = typeof args.seed === 'number' ? args.seed : randomInt(2 ** 32)
  return (hooks.generator ?? seededGenerator)(seed)
}

/** The longest text a create writes in one section. */
export const TEXT_MAX = 8000

/** The arguments of a create that are the text of a section, with the section's heading. */
export const SECTION_ARGS = {
  goal: 'Goal',
  criteria: 'Success criteria',
  tests: 'Tests',
  notes: 'Notes',
  question: 'Question',
} as const
type SectionArg = keyof typeof SECTION_ARGS

/** The sections of a new item that a create can fill, by kind. A kind left out has none. */
const SECTIONS_OF: Partial<Record<string, readonly SectionArg[]>> = {
  task: ['goal', 'criteria', 'tests', 'notes'],
  epic: ['goal', 'criteria', 'tests', 'notes'],
  question: ['question'],
}

/** A control character other than a line break and a tab. */
const TEXT_CONTROL = /[\u0000-\u0008\u000b-\u001f\u007f]/

/**
 * The problem with `text` as the text of one section, or null. It may not start another section: no `#` or `##`
 * heading, in a fenced block no `##` line either (not every reader of a body skips a block), and no block left open,
 * which would take the sections after it.
 */
function sectionProblem(text: unknown): string | null {
  if (typeof text !== 'string' || text.length > TEXT_MAX || TEXT_CONTROL.test(text)) {
    return `must be text of at most ${TEXT_MAX} characters, with no control character but line breaks and tabs`
  }
  let fence: Fence | null = null
  for (const line of text.split('\n')) {
    if (/^\s*##(\s|$)/.test(line) || (fence === null && /^\s*#(\s|$)/.test(line))) {
      return 'must not hold a # or ## heading: use ### or plain text'
    }
    if (fence === null) fence = openingFence(line)
    else if (closesFence(line, fence)) fence = null
  }
  return fence === null ? null : 'has a code block that is not closed'
}

/** The problem with `create`'s arguments, or null. Runs before the lock is taken. */
export function checkCreate(args: Record<string, unknown>): string | null {
  const { kind, epic, title } = args
  if (args.root !== undefined && !ROOT_NAMES.includes(args.root as RootName)) {
    return 'root must be "shared" or "private"'
  }
  if (kind !== undefined && !Object.hasOwn(KIND_IDS, kind as string)) {
    return 'kind must be "task", "epic", "proposal", "question" or "spike"'
  }
  if (typeof title !== 'string' || title.trim() !== title || title === '' || title.length > TITLE_MAX || CONTROL.test(title)) {
    return `title must be text of 1 to ${TITLE_MAX} characters, with no line break or other control character and no space at either end`
  }
  if (kind === 'epic' || kind === 'spike') {
    if (epic !== undefined) return `${kind === 'epic' ? 'an epic' : 'a spike'} is part of no epic: leave epic out`
  } else if (typeof epic !== 'string' || !EPIC_ID.test(epic)) {
    return `a ${(kind as string | undefined) ?? 'task'} needs epic, the id of its epic, such as ep-002-va`
  }
  const { raisedBy, run } = args
  if (raisedBy !== undefined && !(typeof raisedBy === 'string' && ITEM_ID.test(raisedBy))) {
    return `raisedBy must be the id of an item, matching ${ID_PATTERN}`
  }
  if (run !== undefined && !(typeof run === 'string' && run !== '' && run.length <= RUN_MAX && !CONTROL.test(run))) {
    return `run must be text of 1 to ${RUN_MAX} characters, with no line break or other control character`
  }
  const asked = (['options', 'recommended'] as const).find((name) => args[name] !== undefined)
  if (asked !== undefined && (kind ?? 'task') !== QUESTION) return `${asked} is for a question: leave it out`
  for (const name of Object.keys(SECTION_ARGS) as SectionArg[]) {
    if (args[name] === undefined) continue
    if (!SECTIONS_OF[(kind as string | undefined) ?? 'task']?.includes(name)) return `${name} is no section of this kind: leave it out`
    const wrong = sectionProblem(args[name])
    if (wrong !== null) return `${name} ${wrong}`
  }
  const own = ['kind', 'epic', 'title', 'seed', 'root', 'raisedBy', 'run', 'options', 'recommended', 'suggest']
  const keys = [...own, ...Object.keys(SECTION_ARGS)]
  const problem = optionsProblem(args.options, args.recommended) ?? suggestProblem(args.suggest)
  return problem ?? checkSeed(args) ?? onlyKeys(args, keys)
}

const DRAFT_BODY = '## Features\n\n## Decision\n'

/** The body of an item of `kind`: each section's heading, with the text its argument gives. */
function sectionsOf(kind: CreatableKind, args: Record<string, unknown>): string {
  return (SECTIONS_OF[kind] ?? [])
    .map((name) => {
      const text = String(args[name] ?? '').replace(/^\s*\n|\s+$/g, '')
      return `## ${SECTION_ARGS[name]}\n${text === '' ? '' : `\n${text}\n`}`
    })
    .join('\n')
}

/**
 * A new item: a task or an epic starts `ready`, with the parts a task has; a proposal starts as a `draft`, with the two
 * parts 0.10 names; a spike starts `planned`, with its title as the one heading; a question starts `open`, with the
 * question and, for later, its decision. A `run` is written as a `run:` line right after `status:`, where the provider
 * puts every field of its own, a section's argument as its text, and a `raisedBy` as the item's one `raised-by` link. A question's `options` and
 * `recommended` are written as fields there too, and so is any kind's `suggest`.
 */
const fileOf = (id: string, kind: CreatableKind, title: string, args: Record<string, unknown>): string => {
  const status = { task: 'ready', epic: 'ready', proposal: 'draft', spike: 'planned', question: 'open' }[kind]
  const run = typeof args.run === 'string' ? `run: ${JSON.stringify(args.run)}\n` : ''
  const options = Array.isArray(args.options) ? `options: ${JSON.stringify(args.options)}\n` : ''
  const recommended = typeof args.recommended === 'string' ? `recommended: ${JSON.stringify(args.recommended)}\n` : ''
  const suggest = typeof args.suggest === 'string' ? `suggest: ${JSON.stringify(args.suggest)}\n` : ''
  const raised = typeof args.raisedBy === 'string' ? `\n  - { type: ${RAISED_BY}, to: ${args.raisedBy} }` : ' []'
  const links = `links:${raised}`
  const first = `id: ${id}\nkind: ${kind}\nstatus: ${status}\n${run}${options}${recommended}${suggest}`
  const fields = `${first}title: ${JSON.stringify(title)}\nowners: []\n${links}`
  const head = `---\n${fields}\n---\n\n`
  if (kind === 'spike') return `${head}# ${title}\n`
  if (kind === 'proposal') return head + DRAFT_BODY
  const sections = sectionsOf(kind, args)
  return head + (kind === 'question' ? `${sections}\n## Decision\n` : sections)
}

const exists = async (path: string): Promise<boolean> => {
  try {
    await stat(path)
    return true
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return false
    throw error
  }
}

/** The folder in the working tree that holds epic `epic`, or null. */
export async function epicFolder(epicsDir: string, epic: string): Promise<string | null> {
  let names: string[]
  try {
    names = (await readdir(epicsDir, { withFileTypes: true })).filter((entry) => entry.isDirectory()).map((entry) => entry.name).sort()
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return null
    throw error
  }
  return names.find((name) => EPIC_FOLDER.exec(name)?.[1] === epic) ?? null
}

/**
 * The refusal for an epic the root has no folder for. An epic that a previous root holds is named, with where. A
 * private item may be for an epic of either root, which the refusal says.
 */
async function noEpic(root: string, layout: Layout, epic: string, into: RootName): Promise<string> {
  const where = `in the working tree (${layout.root}/epics/)${into === 'private' ? ' or the private root' : ''}`
  const refusal = `there is no epic ${epic} ${where}; create it first`
  if (layout.previous.length === 0) return refusal
  const { items } = await readEpicFiles(root, null, layout)
  const old = items.find((found) => found.item.kind === 'epic' && found.item.id === epic)
  if (old === undefined) return refusal
  return `${refusal}; ${epic} is at ${dirname(old.path)}, under a previous root, which a new item does not go to`
}

/** Makes `dir` and its missing parents, and syncs the directories that gained an entry, so the new file survives a crash. */
export async function makeDirectory(dir: string): Promise<void> {
  const first = await mkdir(dir, { recursive: true })
  if (first === undefined) return
  // On Windows `mkdir` answers with the `\\?\` form of the path, so both sides are compared in that form.
  const last = toNamespacedPath(first)
  for (let made = dir; ; made = dirname(made)) {
    await syncDirectory(dirname(made))
    if (toNamespacedPath(made) === last) return
  }
}

/**
 * Writes a new item: the number is the next free one for the kind across every ref and the working tree, the suffix is
 * drawn until the id is free, and the file goes in the epic's `tasks/` folder, or its `proposals/` folder for a
 * proposal and its `questions/` folder for a question (an epic gets its own folder with an `epic.md`, and a spike its
 * own folder, `<id>-<slug>/record.md`, in the layout's spikes folder, with no epic). The item goes under the layout's
 * root, never under a `previous` one, and the number is free across the roots of all of them. With `root: private`
 * it goes under `privateDir` instead, in a folder named by its epic's id alone (the epic may be a shared one, whose
 * folder has a longer name), and the reply names no file, because nothing in the private root is committed. The number
 * is free across the private root too, and a private id is never looked for in a ref. The caller holds the lock of the
 * root written to. The reply carries the item as read back from disk and the file it wrote.
 */
export async function createLocked(
  root: string,
  args: Record<string, unknown>,
  hooks: IdHooks,
  layout: Layout = DEFAULT_LAYOUT,
  privateDir: string | null = null,
): Promise<ApplyResultInput> {
  const kind = (args.kind ?? 'task') as CreatableKind
  const title = args.title as string
  const { prefix, width } = KIND_IDS[kind]
  const into = rootOfCreate(args)
  if (into === 'private' && privateDir === null) return refused('create: the private root has no folder to be in')
  const sharedEpics = join(root, layout.root, 'epics')
  const epicsDir = into === 'private' ? join(privateDir as string, 'epics') : sharedEpics

  let folder: string | null = null
  if (kind !== 'epic' && kind !== 'spike') {
    const epic = args.epic as string
    folder = await epicFolder(epicsDir, epic)
    if (folder === null && into === 'private' && (await epicFolder(sharedEpics, epic)) !== null) folder = epic
    if (folder === null) return refused(await noEpic(root, layout, epic, into))
  }

  const look = hooks.look ?? takenIds
  let id: string
  try {
    const number = nextNumber(await look(root, layout, privateDir), prefix)
    const next = generatorFor(args, hooks)
    id = await drawFreeId({ prefix, number, width, next, look: () => look(root, layout, privateDir) })
  } catch (error) {
    if (error instanceof IdSourceError) return refused(`create: ${error.message}`)
    throw error
  }

  const name = `${id}-${slugOf(title)}`
  const subfolder = kind === 'proposal' ? 'proposals' : kind === 'question' ? 'questions' : 'tasks'
  const epicName = into === 'private' ? id : name
  const spikesDir = into === 'private' ? join(privateDir as string, 'spikes') : join(root, spikeDirOf(layout))
  const absolute =
    kind === 'spike'
      ? join(spikesDir, name, 'record.md')
      : kind === 'epic'
        ? join(epicsDir, epicName, 'epic.md')
        : join(epicsDir, folder as string, subfolder, `${name}.md`)
  if (await exists(absolute)) return refused(`${absolute} already exists; nothing was written`)
  await makeDirectory(dirname(absolute))
  await replaceFile(absolute, Buffer.from(fileOf(id, kind, title, args), 'utf8'), 0o644)

  const read = await readItemFile(absolute)
  if (!read.ok) throw new Error(`${absolute} does not read back after the write: ${read.reason}`)
  const checked = readItem(read.frontmatter)
  if (!checked.ok) throw new Error(`${absolute} does not read back after the write: ${checked.reason}`)
  if (checked.item.id !== id || checked.item.title !== title) throw new Error(`${absolute} does not read back as the item that was written`)
  const path = pathOf(root, privateDir, absolute)
  const epic = folder === null ? null : (EPIC_FOLDER.exec(folder)?.[1] as string)
  const { body, bodyLine, version } = read
  const found = { item: checked.item, epic, root: into, path, absolute, body, bodyLine, version }
  return {
    outcome: 'ok',
    // A new item's body is the template's, which has no entry of any part, so nothing is looked up in the scan.
    task: toTask(found, true, [found]),
    version: found.version,
    files: into === 'private' ? [] : [path],
    items: [{ key: `plan:${id}`, version: found.version, from: null, to: stateOf(kind, found.item.status) }],
  }
}
