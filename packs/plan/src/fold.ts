import { readFile, stat } from 'node:fs/promises'
import { isDeepStrictEqual } from 'node:util'
import type { ApplyResultInput } from '@collide/pack-sdk'
import { failpoint, replaceFile } from './atomic.ts'
import { addLinkLine, chain, setStatusLine } from './frontmatter-edit.ts'
import { FOLDED_INTO, ID_PATTERN, stateOf } from './item.ts'
import { dayOf, expectedAfter, fieldEdits, movePlan } from './move-fields.ts'
import { onlyKeys, refused, stringArg } from './op-util.ts'
import { BODY_CAP, findFence, parseFrontmatter, versionOf } from './read-file.ts'
import { scanEpics, toTask } from './scan.ts'
import type { FoundItem, Scan } from './scan.ts'
import { taskLinkRefusal } from './task-links.ts'
import type { Asker } from './transitions.ts'
import type { Layout } from './layout.ts'

export const FOLD = 'fold'

const idRegex = new RegExp(ID_PATTERN)
const SUCCESS_HEADING = /^## Success criteria[ \t]*\r?\n?$/

/**
 * The line a fold adds to the target's `## Success criteria` (0.10, Task flow): the day, then the source's id and
 * title. This is the one place its words are; the review (Stage 9a) names the line from here.
 */
export const FOLD_LINE = (date: string, id: string, title: string): string => `- (folded in ${date}) ${id}: ${title}`

/** A line of the section that an earlier fold of `id` wrote, in any day. */
const foldedBy = (id: string): RegExp => new RegExp(`^- \\(folded in [0-9]{4}-[0-9]{2}-[0-9]{2}\\) ${id}: `)

/** The problem with `fold`'s arguments, or null. Runs before the lock is taken. */
export function checkFold(args: Record<string, unknown>): string | null {
  const into = stringArg(args, 'into')
  if (into === null || !idRegex.test(into)) return `into must be the id of a task, matching ${ID_PATTERN}`
  return onlyKeys(args, ['into'])
}

/**
 * The refusal for a request that did not come from a person at the app or the CLI, in the provider's own words, or
 * null. This is the second wall: the daemon refuses a run's agent first. It cannot tell a run's agent from a workflow,
 * which the daemon tells the provider as `agent` too, so it refuses both.
 */
export function foldWall(id: string, asker: Asker | null | undefined): string | null {
  if (asker?.kind !== 'agent') return null
  const who = typeof asker.run === 'string' && asker.run !== '' ? `the agent of run ${asker.run}` : 'an agent'
  return `only a person may fold ${id}; this request came from ${who}, and a person does it in the app or the CLI`
}

/**
 * Makes the `## Success criteria` section end with `line`: after what the section has, before the next heading. A
 * body with no such section gets it at its end. A section that already has a line of an earlier fold of `id` is left
 * alone, so the same fold sent again after a kill does not add a second line.
 */
export function withSuccessLine(body: string, line: string, id: string, eol: string): string {
  const lines = body.match(/[^\n]*\n|[^\n]+$/g) ?? []
  const at = lines.findIndex((text) => SUCCESS_HEADING.test(text))
  if (at === -1) {
    const kept = body.replace(/\s+$/, '')
    const lead = /^(?:[ \t]*\r?\n)+/.exec(body)?.[0] ?? eol
    return `${kept === '' ? lead : `${kept}${eol}${eol}`}## Success criteria${eol}${eol}${line}${eol}`
  }
  let end = at + 1
  while (end < lines.length && !/^#{1,2}[ \t]/.test(lines[end] as string)) end++
  const section = lines.slice(at + 1, end)
  if (section.some((text) => foldedBy(id).test(text))) return body
  const held = section
    .join('')
    .replace(/^(?:[ \t]*\r?\n)+/, '')
    .replace(/\s+$/, '')
  const heading = `${(lines[at] as string).replace(/\r?\n?$/, '')}${eol}`
  const rest = lines.slice(end).join('')
  const kept = held === '' ? '' : `${held}${eol}`
  return `${lines.slice(0, at).join('')}${heading}${eol}${kept}${line}${eol}${rest === '' ? '' : `${eol}${rest}`}`
}

/** What stops `source` from being folded into the task `into`, in words, or null. */
function foldProblem(source: FoundItem, scan: Scan, into: string): string | null {
  const { id, links, status } = source.item
  const link = taskLinkRefusal(FOLDED_INTO, source, scan, into)
  if (link !== null) return link
  const folded = links.find((entry) => entry.type === FOLDED_INTO)
  if (folded !== undefined) return `${id} is already folded into ${folded.to}; an item is folded once`
  const left = stateOf(source.item.kind, status).category
  if (left === 'dropped') return `${id} is already dropped; only an item that is not dropped is folded`
  if (left === 'done') return `${id} is ${status}; done work is not folded: what it left open is carried (carries)`
  const target = scan.items.find((other) => other.item.id === into) as FoundItem
  const category = stateOf(target.item.kind, target.item.status).category
  if (category === 'done' || category === 'dropped') {
    return `${into} is ${target.item.status}; a task is folded into one that is still open`
  }
  if (source.root === 'shared' && target.root === 'private') {
    return `${id} would link to ${into}, which is private; keep ${into} first, or fold into a task in the shared plan`
  }
  return null
}

/**
 * Folds the task `id` into the task `args.into` (0.10, Task flow): the target's `## Success criteria` gets
 * {@link FOLD_LINE}, and the source is linked `folded-into` the target and set `dropped` with the reason
 * `folded into <target>` and the move's other three fields (`movePlan`, as `setStatus` writes them). The caller holds
 * the lock of every root that exists, the shared one first, as `reid` does, and has refused a run's agent.
 *
 * Both files are worked out and checked before either is written, so a refusal writes nothing. The target is written
 * first, then the source. A write of the source that fails puts the target back as it was. A kill between the two
 * leaves each file whole, the line in the target and the source not yet dropped; the same fold sent again finds the
 * line and writes only the source. The target's own frontmatter is never changed, and a run that works on it is not
 * told: the one place the line lands is the target's file.
 */
export async function foldLocked(
  root: string,
  id: string,
  version: string,
  args: Record<string, unknown>,
  asker: Asker | null,
  layout: Layout,
  privateDir: string | null,
): Promise<ApplyResultInput> {
  const into = args.into as string
  const scan = await scanEpics(root, null, layout, privateDir)
  const source = scan.items.find((found) => found.item.id === id)
  if (source === undefined) return refused(`there is no item ${id}`)
  const sourceBytes = await readFile(source.absolute)
  if (versionOf(sourceBytes) !== source.version) {
    return refused(`${source.path} changed while it was being read; send the op again`)
  }
  if (version !== source.version) return { outcome: 'conflict', current: toTask(source, true, scan.items) }

  const problem = foldProblem(source, scan, into)
  if (problem !== null) return refused(problem)
  const day = dayOf({ asker })
  if (day === null) {
    const said = `fold ${id} writes the day, and the day is actor.at (YYYY-MM-DD), which the daemon sets`
    return refused(`${said}; there is none`)
  }
  const target = scan.items.find((found) => found.item.id === into) as FoundItem
  const targetBytes = await readFile(target.absolute)
  if (versionOf(targetBytes) !== target.version) {
    return refused(`${target.path} changed while it was being read; send the op again`)
  }

  // The source: dropped, linked, with the reason. Only those lines change, which the frontmatter read back proves.
  const sourceFence = findFence(sourceBytes, sourceBytes.length)
  if (!sourceFence.ok) return refused(`${source.path}: ${sourceFence.reason}`)
  const sourceText = sourceBytes.subarray(sourceFence.start, sourceFence.end).toString('utf8')
  const parsed = parseFrontmatter(sourceText)
  if (!parsed.ok) return refused(`${source.path}: ${parsed.reason}`)
  const plan = movePlan(source, 'dropped', `folded into ${into}`, { asker })
  if ('problem' in plan) return refused(plan.problem)
  const edited = chain(
    sourceText,
    (text) => setStatusLine(text, 'dropped'),
    (text) => addLinkLine(text, FOLDED_INTO, into),
    ...fieldEdits(plan.fields, plan.drop),
  )
  if (!edited.ok) return refused(`${source.path}: ${edited.reason}`)
  const stored = Array.isArray(parsed.value.links) ? parsed.value.links : []
  const expected = {
    ...expectedAfter(parsed.value, 'dropped', plan.fields, plan.drop),
    links: [...stored, { type: FOLDED_INTO, to: into }],
  }
  const reparsed = parseFrontmatter(edited.text)
  if (!reparsed.ok || !isDeepStrictEqual(reparsed.value, expected)) {
    const more = `the line edit would change more than the fold's fields, so nothing was written`
    return refused(`${source.path}: ${more}; edit the file by hand`)
  }
  const sourceContent = Buffer.concat([
    sourceBytes.subarray(0, sourceFence.start),
    Buffer.from(edited.text, 'utf8'),
    sourceBytes.subarray(sourceFence.end),
  ])

  // The target: its body gets the line; the bytes before the body are kept as they are.
  const targetFence = findFence(targetBytes, targetBytes.length)
  if (!targetFence.ok) return refused(`${target.path}: ${targetFence.reason}`)
  const eol = targetFence.start === 5 ? '\r\n' : '\n'
  const body = targetBytes.subarray(targetFence.bodyStart).toString('utf8')
  const line = FOLD_LINE(day, id, source.item.title)
  const written = withSuccessLine(body, line, id, eol)
  if (Buffer.byteLength(written) > BODY_CAP) {
    return refused(`${target.path}: the body would be over the ${BODY_CAP}-byte cap`)
  }
  const targetContent = Buffer.concat([targetBytes.subarray(0, targetFence.bodyStart), Buffer.from(written, 'utf8')])
  const targetChanged = written !== body
  const targetMode = (await stat(target.absolute)).mode & 0o777

  if (targetChanged) await replaceFile(target.absolute, targetContent, targetMode)
  failpoint('between-files')
  try {
    await replaceFile(source.absolute, sourceContent, (await stat(source.absolute)).mode & 0o777)
  } catch (error) {
    if (targetChanged) {
      try {
        await replaceFile(target.absolute, targetBytes, targetMode)
      } catch (restore) {
        const why = restore instanceof Error ? restore.message : String(restore)
        const first = error instanceof Error ? error.message : String(error)
        throw new Error(`${first}; and ${target.path} could not be put back as it was: ${why}`)
      }
    }
    throw error
  }

  const after = await scanEpics(root, null, layout, privateDir)
  const changed = [source, target].map((found) => {
    const read = after.items.find((item) => item.item.id === found.item.id)
    if (read === undefined) throw new Error(`${found.path} does not read back after the write`)
    return read
  }) as [FoundItem, FoundItem]
  const [sourceAfter, targetAfter] = changed
  const dropped = stateOf('task', 'dropped')
  const targetState = stateOf('task', target.item.status)
  return {
    outcome: 'ok',
    task: toTask(sourceAfter, true, after.items),
    version: sourceAfter.version,
    files: changed.filter((found) => found.root === 'shared').map((found) => found.path),
    items: [
      { key: `plan:${id}`, version: sourceAfter.version, from: stateOf('task', source.item.status), to: dropped },
      { key: `plan:${into}`, version: targetAfter.version, from: targetState, to: targetState },
    ],
  }
}
