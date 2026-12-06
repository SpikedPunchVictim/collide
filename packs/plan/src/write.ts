import { mkdir, readFile, stat } from 'node:fs/promises'
import { join } from 'node:path'
import { isDeepStrictEqual } from 'node:util'
import type { ApplyParamsOutput, ApplyResultInput } from '@collide/pack-sdk'
import { replaceFile } from './atomic.ts'
import { CheckoutError, isMainCheckout, resolveCheckout } from './checkout.ts'
import { addLinkLine, chain, clearOwnersLine, setOwnerLine, setStatusLine } from './frontmatter-edit.ts'
import { checkCreate, CREATE, createLocked, rootOfCreate } from './create.ts'
import { FEATURE_OPS } from './feature-ops.ts'
import type { IdHooks } from './ids.ts'
import { FEATURE_TARGET_EXAMPLE, parseFeatureTarget } from './feature-target.ts'
import {
  BLOCKED_BY,
  CARRIES,
  CATEGORIES,
  FOLDED_INTO,
  hasOwnStatuses,
  ID_PATTERN,
  IMPLEMENTS,
  INCLUDES,
  INFORMS,
  PROPOSAL,
  PROPOSAL_STATUSES,
  QUESTION,
  QUESTION_STATUSES,
  readItem,
  SPIKE,
  SPIKE_STATUSES,
  SUPERSEDES,
  stateOf,
  statusesOf,
} from './item.ts'
import { describeFeatures, featuresOf } from './links.ts'
import { LOCK_FILE, withLock } from './lock.ts'
import type { LockOptions } from './lock.ts'
import { article, CONTROL, onlyKeys, refused, stringArg } from './op-util.ts'
import type { Frontmatter, OpContext, OpSpec, Prepared } from './op-util.ts'
import { expectedAfter, fieldEdits, movePlan } from './move-fields.ts'
import type { MovePlan } from './move-fields.ts'
import { noteProblem, PERSON_OPS, proposalMove } from './person-ops.ts'
import { checkMove, MOVE, moveLocked, moveWall } from './move.ts'
import { checkReid, REID, reidLocked } from './reid.ts'
import { checkRenameSection, RENAME_SECTION, renameSectionLocked } from './rename-section.ts'
import { BODY_CAP, findFence, parseFrontmatter, readItemFile, versionOf } from './read-file.ts'
import { DEFAULT_LAYOUT, rootsOf, spikesDirsOf } from './layout.ts'
import type { Layout } from './layout.ts'
import { scanEpics, toTask } from './scan.ts'
import type { FoundItem, RootName, Scan } from './scan.ts'
import { agentRefusal, moveRefusal, personOnlyWrite } from './transitions.ts'
import type { Asker } from './transitions.ts'

export { TEMP_SUFFIX } from './atomic.ts'

const SET_STATUS = 'setStatus'
const LINK = 'link'
const CLAIM = 'claim'
const UNCLAIM = 'unclaim'

const idRegex = new RegExp(ID_PATTERN)

/** The link types `link` writes. */
const STORED_LINKS: readonly string[] = [BLOCKED_BY, IMPLEMENTS, INFORMS, INCLUDES, SUPERSEDES, FOLDED_INTO, CARRIES]

/**
 * The status values `setStatus` takes for any kind: the five categories, and the own words of a proposal, a spike and a
 * question. A question's `resolved` is one of them so that `prepare` can refuse it in its own words.
 */
const SET_STATUS_VALUES: readonly string[] = [
  ...new Set([
    ...CATEGORIES,
    ...PROPOSAL_STATUSES.map((status) => status.name),
    ...SPIKE_STATUSES.map((status) => status.name),
    ...QUESTION_STATUSES.map((status) => status.name),
  ]),
]

/** What a `status` may be, kind by kind: the refusal for a word that no kind has lists them all. */
const STATUS_WORDS = [
  `${CATEGORIES.join(', ')} for a task or an epic`,
  `${PROPOSAL_STATUSES.map((status) => status.name).join(', ')} for a proposal`,
  `${SPIKE_STATUSES.map((status) => status.name).join(', ')} for a spike`,
  `${QUESTION_STATUSES.map((status) => status.name).join(', ')} for a question`,
].join('; ')

/** The kinds that a proposal's `includes` may hold. */
const INCLUDED_KINDS: readonly string[] = ['task', SPIKE, QUESTION]

const SUPERSEDES_RULE =
  'supersedes links a proposal to a proposal, a spike to a spike, a task to a task, or a question to a question'

/** The kinds that may supersede an item of their own kind. */
const SUPERSEDING_KINDS: readonly string[] = [PROPOSAL, SPIKE, 'task', QUESTION]

/** What the refusal of a task-to-task link says of an item that cannot be its own target, and of a missing one. */
const TASK_LINK_VERBS: Record<string, { verb: string; itself: string }> = {
  [FOLDED_INTO]: { verb: 'fold into', itself: 'be folded into itself' },
  [CARRIES]: { verb: 'carry', itself: 'carry itself' },
}

/**
 * What stops an `includes` or `supersedes` link from `source` to `to`, or null. Both name an item, and each starts from
 * the kind its rule names. An `includes` is a proposal's, to a task, a spike or a question. A `supersedes` joins two
 * proposals, two spikes, two tasks or two questions.
 */
function planningLinkRefusal(type: string, source: FoundItem, scan: Scan, to: string): string | null {
  const { id, kind } = source.item
  if (to.includes('#')) return `${type} names an item, not a feature, so ${to} cannot be its target`
  if (type === INCLUDES && kind !== PROPOSAL) {
    return `${id} is ${article(kind)}; ${INCLUDES} links from a proposal to the tasks, spikes and questions it holds`
  }
  const target = scan.items.find((other) => other.item.id === to)
  if (target === undefined) return `there is no item ${to} to ${type === INCLUDES ? 'include' : 'supersede'}`
  const targetKind = target.item.kind
  if (type === INCLUDES) {
    if (INCLUDED_KINDS.includes(targetKind)) return null
    return `${to} is ${article(targetKind)}; ${INCLUDES} holds a task, a spike or a question`
  }
  if (!SUPERSEDING_KINDS.includes(kind) || targetKind !== kind) {
    return `${id} is ${article(kind)} and ${to} is ${article(targetKind)}; ${SUPERSEDES_RULE}`
  }
  return to === id ? `${id} cannot supersede itself` : null
}

/**
 * What stops a `folded-into` or `carries` link from `source` to `to`, or null. Both join a task to a task, and a task
 * is folded once: a second `folded-into` names the first.
 */
function taskLinkRefusal(type: string, source: FoundItem, scan: Scan, to: string): string | null {
  const { id, kind, links } = source.item
  const { verb, itself } = TASK_LINK_VERBS[type] as { verb: string; itself: string }
  const rule = `${type} links a task to a task`
  if (to.includes('#')) return `${type} names an item, not a feature, so ${to} cannot be its target`
  if (kind !== 'task') return `${id} is ${article(kind)}; ${rule}`
  if (to === id) return `${id} cannot ${itself}`
  const target = scan.items.find((other) => other.item.id === to)
  if (target === undefined) return `there is no item ${to} to ${verb}`
  if (target.item.kind !== 'task') return `${to} is ${article(target.item.kind)}; ${rule}`
  const folded = links.find((link) => link.type === FOLDED_INTO)
  if (type === FOLDED_INTO && folded !== undefined && folded.to !== to) {
    return `${id} is already folded into ${folded.to}; an item is folded once`
  }
  return null
}

const NO_PACK_DATA =
  "create: root private needs the pack's data folder, and there is none: COLLIDE_PACK_DATA is not set to an absolute " +
  'folder (a command that runs without the daemon has none)'
const NOT_MAIN = 'create: root private is for the main checkout, and checkout names another: leave checkout out'

/**
 * A proposal's status write: the table and rules of the ops. `deferred` has its own op, which takes the trigger that a
 * deferred proposal is held for, so a status write to it is refused (after the table, whose message names the moves).
 */
function setProposalStatus(
  found: FoundItem,
  scan: Scan,
  frontmatter: Frontmatter,
  status: string,
  context: OpContext,
  plan: MovePlan,
): Prepared {
  const { id, status: from } = found.item
  if (status === 'deferred' && from !== 'deferred') {
    const table = moveRefusal(id, from, status)
    const use = 'a deferred proposal holds its trigger, so use defer, which takes it'
    return { kind: 'refuse', message: table ?? `${id} cannot be set to deferred: ${use}` }
  }
  return proposalMove(found, scan, frontmatter, status, context, plan.fields, plan.drop)
}

const OPS: Record<string, OpSpec> = {
  ...PERSON_OPS,
  ...FEATURE_OPS,
  [SET_STATUS]: {
    check: (args) => {
      const { status, category } = args
      if (status !== undefined && category !== undefined) return 'give either status or category, not both'
      const given = status ?? category
      if (given === undefined) return `give status or category, one of ${CATEGORIES.join(', ')}`
      // A task's and an epic's status is named after its category (0.10), so `category` takes those five. A proposal's
      // or a spike's status is one of its own words, and `prepare` checks the value against the kind of the item.
      if (typeof given !== 'string' || !(status === undefined ? CATEGORIES : SET_STATUS_VALUES).includes(given)) {
        if (status === undefined) return `category must be one of ${CATEGORIES.join(', ')}`
        return `status must be one of ${STATUS_WORDS}`
      }
      const reasonProblem = args.reason === undefined ? null : noteProblem('reason', args.reason)
      return reasonProblem ?? onlyKeys(args, ['status', 'category', 'reason'])
    },
    prepare: (found, scan, args, frontmatter, context) => {
      const { kind, id } = found.item
      const status = (args.status ?? args.category) as string
      const allowed = statusesOf(kind).map((candidate) => candidate.name)
      if (hasOwnStatuses(kind) && args.category !== undefined) {
        const message = `${id} is a ${kind}, whose statuses are its own: give status, one of ${allowed.join(', ')}`
        return { kind: 'refuse', message }
      }
      if (!allowed.includes(status)) {
        const what = hasOwnStatuses(kind) ? `a ${kind}` : `an item of kind ${kind}`
        const message = `${id} is ${what}; its status is one of ${allowed.join(', ')}, not ${status}`
        return { kind: 'refuse', message }
      }
      if (kind === QUESTION && status === 'resolved') {
        const message = `${id} cannot be set to resolved: a question is resolved by the resolve op, which records who`
        return { kind: 'refuse', message }
      }
      if (kind === QUESTION && found.item.status === 'resolved') {
        const message = `${id} is resolved, and moving it would leave its resolved_by behind; reopen it by hand`
        return { kind: 'refuse', message }
      }
      if (found.item.status === status) return { kind: 'nothing' }
      const plan = movePlan(found, status, args.reason as string | undefined, context)
      if ('problem' in plan) return { kind: 'refuse', message: plan.problem }
      if (kind === PROPOSAL) return setProposalStatus(found, scan, frontmatter, status, context, plan)
      return {
        kind: 'edit',
        edit: (text) => chain(text, (t) => setStatusLine(t, status), ...fieldEdits(plan.fields, plan.drop)),
        expected: expectedAfter(frontmatter, status, plan.fields, plan.drop),
      }
    },
  },
  [CLAIM]: {
    check: (args) => {
      const claimant = stringArg(args, 'claimant')
      if (claimant === null || claimant.trim() !== claimant || claimant === '' || claimant.length > 200 || CONTROL.test(claimant)) {
        return 'claimant must be text of 1 to 200 characters, with no line break or other control character and no space at either end'
      }
      return onlyKeys(args, ['claimant'])
    },
    prepare: (found, _scan, args, frontmatter) => {
      const claimant = args.claimant as string
      const { owners } = found.item
      if (owners.includes(claimant)) return { kind: 'nothing' }
      if (owners.length > 0) return { kind: 'refuse', message: `${found.item.id} already shows an owner (${owners.join(', ')}); unclaim it first` }
      return { kind: 'edit', edit: (text) => setOwnerLine(text, claimant), expected: { ...frontmatter, owners: [claimant] } }
    },
  },
  [UNCLAIM]: {
    check: (args) => onlyKeys(args, []),
    prepare: (found, _scan, _args, frontmatter) =>
      found.item.owners.length === 0 ? { kind: 'nothing' } : { kind: 'edit', edit: clearOwnersLine, expected: { ...frontmatter, owners: [] } },
  },
  [LINK]: {
    check: (args) => {
      const to = stringArg(args, 'to')
      const form = `to must be the id of an item, matching ${ID_PATTERN}, or of a feature of a proposal, such as ${FEATURE_TARGET_EXAMPLE}`
      if (to === null || !idRegex.test(to.split('#')[0] as string)) return form
      if (to.includes('#')) {
        const target = parseFeatureTarget(to)
        if (!target.ok) return `to ${to}: ${target.reason}`
      }
      if (args.type !== undefined && !STORED_LINKS.includes(args.type as string)) {
        const quoted = STORED_LINKS.map((name) => `"${name}"`)
        const types = `${quoted.slice(0, -1).join(', ')} or ${quoted.at(-1)}`
        return `type must be ${types}, the link types that are stored`
      }
      return onlyKeys(args, ['to', 'type'])
    },
    prepare: (found, scan, args, frontmatter) => {
      const to = args.to as string
      const type = (args.type ?? BLOCKED_BY) as string
      const { id, links } = found.item
      const stored = Array.isArray(frontmatter.links) ? frontmatter.links : []
      const add = (): Prepared => ({ kind: 'edit', edit: (text) => addLinkLine(text, type, to), expected: { ...frontmatter, links: [...stored, { type, to }] } })

      if (type === BLOCKED_BY) {
        if (to.includes('#')) return { kind: 'refuse', message: `${BLOCKED_BY} names an item, not a feature, so ${to} cannot be its target; to link a task to the feature it builds, use type=${IMPLEMENTS}` }
        if (to === id) return { kind: 'refuse', message: `${id} cannot be blocked by itself` }
        if (!scan.items.some((other) => other.item.id === to)) return { kind: 'refuse', message: `there is no item ${to} to be blocked by` }
        return links.some((link) => link.type === BLOCKED_BY && link.to === to) ? { kind: 'nothing' } : add()
      }

      // informs: the target is an item, and the link blocks nothing.
      if (type === INFORMS) {
        if (to.includes('#')) {
          return { kind: 'refuse', message: `${INFORMS} names an item, not a feature, so ${to} cannot be its target` }
        }
        if (to === id) return { kind: 'refuse', message: `${id} cannot inform itself` }
        if (!scan.items.some((other) => other.item.id === to)) {
          return { kind: 'refuse', message: `there is no item ${to} to inform` }
        }
        return links.some((link) => link.type === INFORMS && link.to === to) ? { kind: 'nothing' } : add()
      }

      // includes and supersedes: the target is an item, the source is of the kind the rule names, and nothing blocks.
      if (type === INCLUDES || type === SUPERSEDES) {
        const message = planningLinkRefusal(type, found, scan, to)
        if (message !== null) return { kind: 'refuse', message }
        return links.some((link) => link.type === type && link.to === to) ? { kind: 'nothing' } : add()
      }

      // folded-into and carries: a task to a task, and nothing blocks.
      if (type === FOLDED_INTO || type === CARRIES) {
        const message = taskLinkRefusal(type, found, scan, to)
        if (message !== null) return { kind: 'refuse', message }
        return links.some((link) => link.type === type && link.to === to) ? { kind: 'nothing' } : add()
      }

      // implements: the target is a feature of a proposal that has it.
      const [itemId] = to.split('#') as [string]
      const proposal = scan.items.find((other) => other.item.id === itemId)
      if (proposal === undefined) return { kind: 'refuse', message: `there is no item ${itemId} to implement a feature of` }
      const { kind } = proposal.item
      if (kind !== PROPOSAL) return { kind: 'refuse', message: `${itemId} is ${/^[aeiou]/.test(kind) ? 'an' : 'a'} ${kind}, not a proposal; ${IMPLEMENTS} links to a feature of a proposal, such as ${FEATURE_TARGET_EXAMPLE}` }
      if (itemId === id) return { kind: 'refuse', message: `${id} cannot implement its own feature` }
      const features = featuresOf(proposal)
      const target = parseFeatureTarget(to)
      if (!target.ok) return { kind: 'refuse', message: `${IMPLEMENTS} links to a feature: give ${itemId}#F<n>; ${describeFeatures(features)}` }
      if (!features.some((feature) => feature.id === target.feature)) return { kind: 'refuse', message: `${itemId} has no feature ${target.feature}; ${describeFeatures(features)}` }
      return links.some((link) => link.type === IMPLEMENTS && link.to === to) ? { kind: 'nothing' } : add()
    },
  },
}

export const OP_NAMES = [...Object.keys(OPS), CREATE, MOVE, REID, RENAME_SECTION]

/** Reads the item back from disk, so the reply is what is on disk. */
async function readBack(found: FoundItem, absolute: string): Promise<FoundItem> {
  const read = await readItemFile(absolute)
  if (!read.ok) throw new Error(`${found.path} does not read back after the write: ${read.reason}`)
  const checked = readItem(read.frontmatter)
  if (!checked.ok) throw new Error(`${found.path} does not read back after the write: ${checked.reason}`)
  return { ...found, item: checked.item, body: read.body, bodyLine: read.bodyLine, version: read.version }
}

async function writeLocked(
  root: string,
  id: string,
  version: string,
  spec: OpSpec,
  args: Record<string, unknown>,
  layout: Layout,
  privateDir: string | null,
  lockedRoot: RootName,
  op: string,
  asker: Asker | null,
): Promise<ApplyResultInput> {
  const scan = await scanEpics(root, null, layout, privateDir)
  const found = scan.items.find((candidate) => candidate.item.id === id)
  if (found === undefined) return refused(`there is no item ${id}`)
  // The lock held is the lock of the root the item was in when the op arrived: a file copied to the other root since
  // then is not written under it.
  if (found.root !== lockedRoot) {
    return refused(`${id} moved to the ${found.root} root while the write waited; send the op again`)
  }
  const { absolute } = found

  // The second wall (the daemon's is the first): before the version is compared, so a stale version hides nothing.
  const write = personOnlyWrite(op, found.item.kind, found.item.status, args)
  const wall = write === null ? null : agentRefusal(id, write, asker)
  if (wall !== null) return refused(wall)

  const bytes = await readFile(absolute)
  if (versionOf(bytes) !== found.version) return refused(`${found.path} changed while it was being read; send the op again`)
  if (version !== found.version) return { outcome: 'conflict', current: toTask(found, true, scan.items) }

  const fence = findFence(bytes, bytes.length)
  if (!fence.ok) return refused(`${found.path}: ${fence.reason}`)
  const text = bytes.subarray(fence.start, fence.end).toString('utf8')
  const parsed = parseFrontmatter(text)
  if (!parsed.ok) return refused(`${found.path}: ${parsed.reason}`)

  const prepared = spec.prepare(found, scan, args, parsed.value, { asker })
  if (prepared.kind === 'refuse') return refused(prepared.message)
  if (prepared.kind === 'nothing') {
    return { outcome: 'ok', task: toTask(found, true, scan.items), version: found.version, files: [], items: [] }
  }

  const edited = prepared.edit(text)
  if (!edited.ok) return refused(`${found.path}: ${edited.reason}`)
  const reparsed = parseFrontmatter(edited.text)
  if (!reparsed.ok || !isDeepStrictEqual(reparsed.value, prepared.expected)) {
    return refused(`${found.path}: the line edit would change more than the one field, so nothing was written; edit the file by hand`)
  }

  let tail = bytes.subarray(fence.end)
  if (prepared.body !== undefined) {
    // The file's own line ending is the one its opening line has. The closing line gets one if it was the last thing.
    const eol = fence.start === 5 ? '\r\n' : '\n'
    const closing = bytes.subarray(fence.end, fence.bodyStart).toString('utf8')
    const rewritten = prepared.body(bytes.subarray(fence.bodyStart).toString('utf8'), eol)
    if (typeof rewritten !== 'string') return refused(rewritten.refuse)
    const body = rewritten
    tail = Buffer.from(`${closing}${closing.endsWith('\n') ? '' : eol}${body}`, 'utf8')
    if (Buffer.byteLength(body) > BODY_CAP) {
      return refused(`${found.path}: the body would be over the ${BODY_CAP}-byte cap`)
    }
  }
  const content = Buffer.concat([bytes.subarray(0, fence.start), Buffer.from(edited.text, 'utf8'), tail])
  await replaceFile(absolute, content, (await stat(absolute)).mode & 0o777)

  const after = await readBack(found, absolute)
  const key = `plan:${id}`
  return {
    outcome: 'ok',
    task: toTask(
      after,
      true,
      scan.items.map((item) => (item === found ? after : item)),
    ),
    version: after.version,
    files: after.root === 'private' ? [] : [after.path],
    items: [{ key, version: after.version, from: stateOf(found.item.kind, found.item.status), to: stateOf(after.item.kind, after.item.status) }],
  }
}

/** Runs `work` holding each lock in turn, the first outermost. Every writer takes them in the same order. */
function withLocks<T>(paths: string[], work: () => Promise<T>, options: LockOptions): Promise<T> {
  return paths.reduceRight((inner, path) => () => withLock(path, inner, options), work)()
}

/** Whether any of the folders is there. */
async function anyFolder(paths: string[]): Promise<boolean> {
  for (const path of paths) {
    try {
      await stat(path)
      return true
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error
    }
  }
  return false
}

/**
 * Protocol v0's `apply` for the markdown provider. `mainRoot` is the main checkout, and a write goes there unless
 * `checkout` names another checkout of the repository (an entry of `git worktree list`; anything else is refused and
 * writes nothing). The shared root is `<checkout>/<layout.root>` (`.collide/planning` by default), and every write
 * to a shared item holds that checkout's own lock file in it, whichever shared root the item is in: a write to an item
 * under a `previous` root changes that file and no other. `create` and `reid` still see every ref when they number or
 * draw an id. `version` is required: a write must say which content it was made against. An op that would change
 * nothing writes nothing and answers `ok` with no `files` and no `items`. Two ops are not about one version of one
 * item: `create` makes an item, so it takes no id and no version, and `reid` rewrites links in several files, each
 * read under the lock, so it takes no version (it refuses one rather than ignore it). `renameSection` is of the same
 * kind and takes no id either: it renames a section in every proposal that has it (`rename-section.ts`). `hooks` are
 * for tests.
 *
 * `packPlanning` is the private root, `<pack data>/planning`, or null when the pack has no data folder. It belongs to
 * the main checkout: a call that names another checkout neither reads nor writes it. A write to a private item holds
 * the lock file in the private root and touches nothing in the repository; `reid`, which may rewrite files in both
 * roots, holds the lock of each root that exists, the shared one first.
 */
export async function applyOp(
  mainRoot: string,
  params: ApplyParamsOutput,
  lock: LockOptions = {},
  hooks: IdHooks = {},
  layout: Layout = DEFAULT_LAYOUT,
  packPlanning: string | null = null,
): Promise<ApplyResultInput> {
  const { op, id, version, checkout } = params
  const spec = Object.hasOwn(OPS, op) ? OPS[op] : undefined
  if (spec === undefined && op !== CREATE && op !== MOVE && op !== REID && op !== RENAME_SECTION) {
    return refused(`unknown op "${op}"; this provider has ${OP_NAMES.join(', ')}`)
  }
  const args = params.args ?? {}

  // The checkout to write in: the main checkout unless one is named. The item is found, version-checked, locked (its
  // own lock file) and written there.
  let root = mainRoot
  if (checkout !== undefined && checkout !== null) {
    try {
      root = await resolveCheckout(mainRoot, checkout)
    } catch (error) {
      if (error instanceof CheckoutError) return refused(`${op}: ${error.message}`)
      throw error
    }
  }
  const planning = join(root, layout.root)
  const privateDir = packPlanning !== null && (await isMainCheckout(mainRoot, root)) ? packPlanning : null
  const lockOf = { shared: join(planning, LOCK_FILE), private: join(privateDir ?? '', LOCK_FILE) }
  const folderOf = { shared: planning, private: privateDir ?? '' }

  if (op === CREATE) {
    if (id !== undefined && id !== null) return refused('create makes the id: leave id out')
    if (version !== undefined && version !== null) return refused('create takes no version: it makes a new item')
    const problem = checkCreate(args)
    if (problem !== null) return refused(`create: ${problem}`)
    const into = rootOfCreate(args)
    if (into === 'private' && packPlanning === null) return refused(NO_PACK_DATA)
    if (into === 'private' && privateDir === null) return refused(NOT_MAIN)
    await mkdir(folderOf[into], { recursive: true })
    return withLock(lockOf[into], () => createLocked(root, args, hooks, layout, privateDir), lock)
  }

  if (op === MOVE) {
    if (typeof id !== 'string' || id === '') return refused('move needs the id of the item to keep')
    const wall = moveWall(id, params.actor ?? null)
    if (wall !== null) return refused(wall)
    if (typeof version !== 'string' || version === '') {
      return refused('move needs the version you last read: send it, so that a move of a changed file can be told')
    }
    const problem = checkMove(args)
    if (problem !== null) return refused(`move: ${problem}`)
    if (packPlanning === null) return refused(NO_PACK_DATA.replace('create:', 'move:'))
    if (privateDir === null) return refused('move: the private root is the main checkout\'s; leave checkout out')
    await mkdir(folderOf.shared, { recursive: true })
    await mkdir(folderOf.private, { recursive: true })
    const keep = () => moveLocked(root, id, version, hooks, layout, privateDir)
    return withLocks([lockOf.shared, lockOf.private], keep, lock)
  }

  if (op === RENAME_SECTION) {
    if (id !== undefined && id !== null) return refused('renameSection works over every proposal: leave id out')
    if (version !== undefined && version !== null) {
      const form = 'send versions, an object that maps an item id to its version, to guard the files you read'
      return refused(`renameSection takes no version: it rewrites several files; ${form}`)
    }
    const problem = checkRenameSection(args)
    if (problem !== null) return refused(`renameSection: ${problem}`)
  } else {
    if (typeof id !== 'string' || id === '') return refused(`${op} needs the id of the item to change`)
    if (op === REID) {
      if (version !== undefined && version !== null) {
        return refused('reid takes no version: it rewrites several files, each read under the lock')
      }
      const problem = checkReid(args)
      if (problem !== null) return refused(`reid: ${problem}`)
    } else if (typeof version !== 'string' || version === '') {
      const why = 'so that a write over a newer file can be told from one over the file you saw'
      return refused(`${op} needs the version you last read: send it, ${why}`)
    }
    const problem = spec === undefined ? null : spec.check(args)
    if (problem !== null) return refused(`${op}: ${problem}`)
  }

  // The roots to lock. A write to one item locks the root that item is in; a reid or a renameSection may rewrite files
  // in any root, so it locks each that exists. A lock file lives in its root, which is made when it has items to
  // write: a shared root that is not there yet is made when a previous root has items.
  const sharedFolders = [...rootsOf(layout), ...spikesDirsOf(layout)].map((path) => join(root, path))
  const locked: RootName[] = []
  const everyRoot = op === REID || op === RENAME_SECTION
  if (everyRoot || privateDir === null) {
    if (await anyFolder(sharedFolders)) locked.push('shared')
    if (everyRoot && privateDir !== null && (await anyFolder([privateDir]))) locked.push('private')
  } else {
    const holder = (await scanEpics(root, null, layout, privateDir)).items.find((candidate) => candidate.item.id === id)
    if (holder !== undefined) locked.push(holder.root)
  }
  if (locked.length === 0) {
    return refused(op === RENAME_SECTION ? 'renameSection: there is no proposal' : `there is no item ${id}`)
  }
  for (const name of locked) await mkdir(folderOf[name], { recursive: true })
  const itemId = id as string
  let work: () => Promise<ApplyResultInput>
  if (op === RENAME_SECTION) work = () => renameSectionLocked(root, args, layout, privateDir)
  else if (spec === undefined) work = () => reidLocked(root, itemId, args, hooks, layout, privateDir)
  else {
    const asker = params.actor ?? null
    const held = locked[0] as RootName
    work = () => writeLocked(root, itemId, version as string, spec, args, layout, privateDir, held, op, asker)
  }
  return withLocks(locked.map((name) => lockOf[name]), work, lock)
}
