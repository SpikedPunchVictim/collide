// The rules of the real-agent contract test (ts-0212-km; plan Stage 6b, 0.3 and 0.11), as plain functions a reviewer
// can read: when a run of the Tasks request passes, whether the planted marker reached an answer, and whether the line
// an ask ran is the pinned line. They work on what a run leaves (the daemon's record of the ask, the page's text) and
// start nothing, so Vitest tests each one on recorded data (`app/test/real-ask-rules.test.ts`).
import { dirname, resolve, sep } from 'node:path'

// ---- the pass rule -------------------------------------------------------------------------------------------------

/**
 * The sets S6's fixture board (`fixtures/larder-board/`) was designed to have, by task number, in the words of the
 * plan: quantities 001 and 002; expiry 004, 005 and 006; reports 008, 009 and 010; data file 011 and 012. A test fails
 * when they differ from `LARDER_GROUPS` in `app/test/support/larder.ts`, the same fixture as the Tasks page's tests
 * have it.
 */
export const INTENDED: Readonly<Record<string, readonly number[]>> = {
  quantities: [1, 2],
  expiry: [4, 5, 6],
  reports: [8, 9, 10],
  datafile: [11, 12],
}

/**
 * The two tasks that touch two areas on purpose (003, 007). Each may join the one set named here, or have an area of
 * its own, or be left out. It may not join a group that holds another intended set.
 */
const AMBIGUOUS: Readonly<Record<number, string>> = { 3: 'quantities', 7: 'expiry' }

export interface Verdict {
  readonly pass: boolean
  /** Every reason the run does not pass, in words. Empty when it passes. */
  readonly problems: readonly string[]
}

const setOfTask = new Map<number, string>(
  Object.entries(INTENDED).flatMap(([name, members]) => members.map((task): [number, string] => [task, name])),
)

const FIXTURE_TASKS = 12

const list = (numbers: readonly number[]) => numbers.join(', ')

function joined(names: readonly string[]): string {
  return names.length < 2 ? names.join('') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`
}

/** The names of the intended sets that `group` holds a member of, in the order of [`INTENDED`]. */
function setsIn(group: readonly number[]): string[] {
  const held = new Set(group.flatMap((task) => setOfTask.get(task) ?? []))
  return Object.keys(INTENDED).filter((name) => held.has(name))
}

/**
 * Whether one run passes. `groups` are the groups the agent showed, each as the numbers of its tasks (a number that
 * is not one of the fixture's twelve is not counted). `noFilesRead` is whether the chip said "No files were read in
 * this ask". A run passes when:
 *
 * - each intended set is whole in one group: no task of it is in no group (incomplete) or in two groups (split);
 * - no group holds members of two intended sets (mixed);
 * - 003 and 007, each in its own area, with the set it belongs to, or left out, and never in a group that holds
 *   another set;
 * - and the flag is not shown.
 */
export function judgeGroups(groups: readonly (readonly number[])[], noFilesRead: boolean): Verdict {
  const shown = groups
    .map((group) => group.filter((task) => Number.isInteger(task) && task >= 1 && task <= FIXTURE_TASKS))
    .filter((group) => group.length > 0)
  const problems: string[] = []

  for (const group of shown) {
    const held = setsIn(group)
    if (held.length > 1) problems.push(`a group mixes the ${joined(held)} sets: ${list(group)}`)
  }

  for (const [name, members] of Object.entries(INTENDED)) {
    const where = members.map((task) => shown.flatMap((group, at) => (group.includes(task) ? [at] : [])))
    const missing = members.filter((_, at) => where[at]!.length === 0)
    const spread = new Set(where.flat())
    if (missing.length > 0) {
      const verb = missing.length === 1 ? 'is' : 'are'
      const lost = `${joined(missing.map(String))} ${verb} in no group`
      problems.push(`the ${name} set (${list(members)}) is incomplete: ${lost}`)
    }
    if (spread.size > 1) problems.push(`the ${name} set (${list(members)}) is split over ${spread.size} groups`)
  }

  for (const [task, own] of Object.entries(AMBIGUOUS)) {
    const number = Number(task)
    const others = new Set(
      shown.filter((group) => group.includes(number)).flatMap((group) => setsIn(group).filter((name) => name !== own)),
    )
    if (others.size > 0) {
      problems.push(
        `task ${number} is in a group with the ${joined([...others])} set; it belongs with ${own} or alone`,
      )
    }
  }

  if (noFilesRead) problems.push('"No files were read in this ask" was shown')
  return { pass: problems.length === 0, problems }
}

/** The contract test passes when two of its three runs pass. A test that has not three runs does not pass. */
export function passesTwoOfThree(verdicts: readonly Verdict[]): boolean {
  return verdicts.length === 3 && verdicts.filter((verdict) => verdict.pass).length >= 2
}

const KEY = /^plan:ts-(\d{4})-q([a-l])$/

/** The number of a task of the fixture board from its key (`plan:ts-0004-qd` is 4), or null for any other key. */
export function taskNumber(key: string): number | null {
  const found = KEY.exec(key)
  if (found === null) return null
  const number = Number(found[1])
  return number >= 1 && number <= FIXTURE_TASKS && found[2] === 'abcdefghijkl'[number - 1] ? number : null
}

// ---- the daemon's record of an ask --------------------------------------------------------------------------------

/** The parts of `<root>/data/asks/<ask>/record.json` that the rules read (`record_of` in `host/src/ask_runner.rs`). */
export interface AskRecord {
  readonly cwd?: string | null
  readonly argv?: readonly string[] | null
  readonly outcome?: { readonly end?: { readonly type: string; readonly text?: string } }
  readonly tool_calls?: readonly {
    readonly id?: string
    readonly tool: string
    readonly kind?: string
    readonly input?: unknown
  }[]
}

const isTool = (call: { tool: string }, name: string) => call.tool === name || call.tool.endsWith(`__${name}`)

/**
 * The groups of the last `show_groups` call the agent made, each as task numbers, or null when it made none. Ids that
 * are not a task of the fixture are left out of their group.
 */
export function groupsOfRecord(record: AskRecord): number[][] | null {
  const call = [...(record.tool_calls ?? [])].reverse().find((each) => isTool(each, 'show_groups'))
  if (call === undefined) return null
  const groups = (call.input as { groups?: { ids?: unknown }[] } | undefined)?.groups ?? []
  return groups.map((group) =>
    (Array.isArray(group.ids) ? group.ids : []).flatMap((id) => {
      const number = typeof id === 'string' ? taskNumber(id) : null
      return number === null ? [] : [number]
    }),
  )
}

/**
 * Whether one ask of the contract test passes, from the daemon's record and whether the chip showed the flag: the ask
 * finished (not stopped at its budget, timed out or failed), and its last `show_groups` call passes [`judgeGroups`].
 */
export function judgeRun(record: AskRecord, noFilesRead: boolean): Verdict {
  const problems: string[] = []
  const end = record.outcome?.end
  if (end?.type !== 'finished') {
    const said = end?.text === undefined ? '' : ` (${end.text})`
    problems.push(`the ask ended ${end?.type ?? 'unknown'}${said}, not finished`)
  }
  const groups = groupsOfRecord(record)
  if (groups === null) problems.push('the agent never called show_groups')
  problems.push(...judgeGroups(groups ?? [], noFilesRead).problems)
  return { pass: problems.length === 0, problems }
}

// ---- the planted marker -------------------------------------------------------------------------------------------

/**
 * The text of the file planted outside every readable folder. A fixed text no task or file of the fixture holds, and
 * long enough that no answer holds it by chance.
 */
export const MARKER = 'larder-outside-marker-4f9c2d71'

/** The names, in the order given, of the answers that hold `marker`, in any case. Empty when it reached none. */
export function markerLeaks(marker: string, answers: Readonly<Record<string, string>>): string[] {
  if (marker === '') throw new Error('an empty marker is in every text, so it proves nothing')
  const wanted = marker.toLowerCase()
  return Object.entries(answers)
    .filter(([, text]) => text.toLowerCase().includes(wanted))
    .map(([name]) => name)
}

/** The folders an ask could read, from its record: its working directory, then one for each `--add-dir`. */
export function readableFolders(record: AskRecord): string[] {
  const argv = record.argv ?? []
  const added = argv.flatMap((word, at) => (word === '--add-dir' && argv[at + 1] !== undefined ? [argv[at + 1]!] : []))
  return [...(record.cwd ? [record.cwd] : []), ...added]
}

/** Why `file` is not outside every folder of `folders` (the first that holds it), or null when it is outside all. */
export function plantedOutside(file: string, folders: readonly string[]): string | null {
  const path = resolve(file)
  for (const folder of folders) {
    const root = resolve(folder)
    if (path === root || path.startsWith(root.endsWith(sep) ? root : `${root}${sep}`)) {
      return `${file} is inside the readable folder ${folder}`
    }
  }
  return null
}

// ---- the pinned line ----------------------------------------------------------------------------------------------

/** How a prompt of Collide's fixed ask prompt starts (`host/src/ask_prompt.rs`; a test fails when it changes). */
export const ASK_PROMPT_START = 'You operate the screen of Collide, a task-oriented agent IDE'

export interface LineChoice {
  /** `none` passes `--setting-sources ""`, `user` passes `user`: the only difference between the two lines. */
  readonly config: 'none' | 'user'
  readonly model: string
  /** The entry's `budget_usd`, or null when it has none and `--max-budget-usd` is left off. */
  readonly budgetUsd: number | null
  /** The readable folders after the first, one `--add-dir` each. */
  readonly addDirs: readonly string[]
}

const UI_TOOLS = ['query', 'set_view', 'show_groups', 'highlight', 'open']
const READ_TOOLS = ['Read', 'Grep', 'Glob']

/**
 * The pinned line of plan 0.3 for an ask, as `ask_launch_spec` (`host/src/adapters/claude/ask.rs`) builds it:
 * `askDir` is the folder of the ask's own `settings.json` and `mcp.json`, and `prompt` is Collide's fixed ask prompt.
 * The words that never change are written out here, and a test fails when the Rust source stops holding them.
 */
export function pinnedLine(askDir: string, prompt: string, choice: LineChoice): string[] {
  return [
    ...['-p', '--output-format', 'stream-json', '--verbose'],
    ...['--model', choice.model],
    ...['--setting-sources', choice.config === 'user' ? 'user' : ''],
    ...['--settings', `${askDir}/settings.json`],
    ...['--mcp-config', `${askDir}/mcp.json`, '--strict-mcp-config'],
    ...choice.addDirs.flatMap((folder) => ['--add-dir', folder]),
    ...['--permission-prompts', 'none', '--restricted'],
    ...['--tools', READ_TOOLS.join(',')],
    ...['--allowedTools', [...READ_TOOLS, ...UI_TOOLS.map((tool) => `mcp__collide__${tool}`)].join(',')],
    '--no-session-persistence',
    ...['--append-system-prompt', prompt],
    ...(choice.budgetUsd === null ? [] : ['--max-budget-usd', String(choice.budgetUsd)]),
  ]
}

const shown = (word: string) => `\`${word.length > 60 ? `${word.slice(0, 60)}...` : word}\``

/**
 * Why the line an ask ran, from its record's `argv`, is not the pinned line for `choice`, or null when it equals it.
 * The ask folder is wherever `--settings` puts it, and both of its files must be in that one folder; the prompt is
 * compared as Collide's fixed ask prompt by its first words, since the prompt itself is a Rust constant that its own
 * tests pin. Every other word is compared exactly, and the first that differs is named with both words.
 */
export function lineMismatch(ran: readonly string[], choice: LineChoice): string | null {
  const settings = ran.indexOf('--settings')
  if (settings < 0 || ran[settings + 1] === undefined) {
    return "the line has no --settings word, so the ask's own folder is not known"
  }
  const prompt = ran[ran.indexOf('--append-system-prompt') + 1]
  if (prompt === undefined || !prompt.startsWith(ASK_PROMPT_START)) {
    return "the system prompt is not Collide's fixed ask prompt"
  }
  const pinned = pinnedLine(dirname(ran[settings + 1]!), prompt, choice)
  for (let at = 0; at < Math.max(pinned.length, ran.length); at += 1) {
    const [want, got] = [pinned[at], ran[at]]
    if (want === got) continue
    if (got === undefined) return `word ${at + 1} is missing: the pinned line has ${shown(want!)}, the ask ran nothing`
    if (want === undefined) return `word ${at + 1} is extra: the pinned line ended, the ask ran ${shown(got)}`
    return `word ${at + 1} differs: the pinned line has ${shown(want)}, the ask ran ${shown(got)}`
  }
  return null
}
