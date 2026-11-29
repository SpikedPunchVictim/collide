import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import {
  ASK_PROMPT_START,
  type AskRecord,
  INTENDED,
  MARKER,
  groupsOfRecord,
  judgeGroups,
  judgeRun,
  lineMismatch,
  markerLeaks,
  passesTwoOfThree,
  pinnedLine,
  plantedOutside,
  readableFolders,
  taskNumber,
} from '../browser/support/real-ask.ts'
import { LARDER_AMBIGUOUS, LARDER_GROUPS, larder } from './support/larder.ts'

// The pass rule of the real-agent contract test (ts-0212-km; plan Stage 6b), the planted marker and the pinned-line
// comparison, over recorded data. Nothing here starts a process: a check's logic is tested on what a run would leave,
// and no test of this file ever runs `claude`.

/** The four intended sets, whole, in four groups. */
const RIGHT = [
  [1, 2],
  [4, 5, 6],
  [8, 9, 10],
  [11, 12],
]

describe("the intended sets are the fixture board's own", () => {
  test('they are the sets the fixture was designed to have', () => {
    expect(Object.entries(INTENDED)).toEqual(Object.entries(LARDER_GROUPS))
  })

  test("the two ambiguous tasks are the fixture's", () => {
    expect(Object.keys(LARDER_AMBIGUOUS).map(Number)).toEqual([3, 7])
  })
})

describe('judgeGroups', () => {
  test('passes when the groups hold the four sets and nothing else, with 003 and 007 left out', () => {
    expect(judgeGroups(RIGHT, false)).toEqual({ pass: true, problems: [] })
  })

  test('passes when 003 joins quantities and 007 joins expiry', () => {
    const groups = [[1, 2, 3], [4, 5, 6, 7], [8, 9, 10], [11, 12]]
    expect(judgeGroups(groups, false)).toEqual({ pass: true, problems: [] })
  })

  test('passes when 003 and 007 are in areas of their own, apart or together', () => {
    expect(judgeGroups([...RIGHT, [3], [7]], false).pass).toBe(true)
    expect(judgeGroups([...RIGHT, [3, 7]], false).pass).toBe(true)
  })

  test('fails a set that is split over two groups', () => {
    const verdict = judgeGroups([[1, 2], [4, 5], [6], [8, 9, 10], [11, 12]], false)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems).toEqual(['the expiry set (4, 5, 6) is split over 2 groups'])
  })

  test('fails a set with a task left out, because the groups then do not hold it', () => {
    const verdict = judgeGroups([[1, 2], [4, 5], [8, 9, 10], [11, 12]], false)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems).toEqual(['the expiry set (4, 5, 6) is incomplete: 6 is in no group'])
  })

  test('fails a group that mixes two sets', () => {
    const verdict = judgeGroups([[1, 2, 11, 12], [4, 5, 6], [8, 9, 10]], false)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems).toContain('a group mixes the quantities and datafile sets: 1, 2, 11, 12')
  })

  test('fails when 003 is placed with the expiry tasks', () => {
    const verdict = judgeGroups([[1, 2], [3, 4, 5, 6], [8, 9, 10], [11, 12]], false)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems).toContain('task 3 is in a group with the expiry set; it belongs with quantities or alone')
  })

  test('fails when 007 is placed with the reports tasks', () => {
    const verdict = judgeGroups([[1, 2], [4, 5, 6], [7, 8, 9, 10], [11, 12]], false)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems).toContain('task 7 is in a group with the reports set; it belongs with expiry or alone')
  })

  test('fails the flag: no files were read, even when the groups are right', () => {
    const verdict = judgeGroups(RIGHT, true)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems).toEqual(['"No files were read in this ask" was shown'])
  })

  test('fails no groups at all, with every set named', () => {
    const verdict = judgeGroups([], false)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems).toHaveLength(4)
  })

  test('reports every problem, not the first', () => {
    const verdict = judgeGroups([[1, 11], [2, 12], [4, 5, 6], [8, 9, 10]], true)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems.length).toBeGreaterThanOrEqual(4)
    expect(verdict.problems).toContain('"No files were read in this ask" was shown')
  })

  test('a task that is not in the fixture counts neither for nor against a run', () => {
    expect(judgeGroups([...RIGHT, [99]], false).pass).toBe(true)
  })
})

describe('judgeRun', () => {
  const show = (groups: number[][]) => ({
    id: 'toolu_1',
    tool: 'mcp__collide__show_groups',
    kind: 'mcp',
    input: {
      surface: 'field',
      title: 'Related',
      groups: groups.map((ids, at) => ({ name: `G${at}`, ids: ids.map(larder) })),
    },
  })
  const finished = { end: { type: 'finished' } }

  test('passes a finished ask whose last lens holds the sets, with a read', () => {
    const record: AskRecord = { outcome: finished, tool_calls: [show(RIGHT)] }
    expect(judgeRun(record, false)).toEqual({ pass: true, problems: [] })
  })

  test('fails an ask that stopped at its budget, saying how it ended', () => {
    const record: AskRecord = { outcome: { end: { type: 'stopped_at_budget' } }, tool_calls: [show(RIGHT)] }
    expect(judgeRun(record, false).problems).toEqual(['the ask ended stopped_at_budget, not finished'])
  })

  test('fails an ask that failed, with the daemon\'s words', () => {
    const record: AskRecord = { outcome: { end: { type: 'failed', text: 'claude was not found on PATH' } } }
    const verdict = judgeRun(record, false)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems[0]).toBe('the ask ended failed (claude was not found on PATH), not finished')
  })

  test('fails an ask that never showed groups, and says so once beside the sets it lacks', () => {
    const verdict = judgeRun({ outcome: finished, tool_calls: [] }, false)
    expect(verdict.pass).toBe(false)
    expect(verdict.problems[0]).toBe('the agent never called show_groups')
    expect(verdict.problems).toHaveLength(5)
  })

  test('fails the flag even when the lens is right', () => {
    const verdict = judgeRun({ outcome: finished, tool_calls: [show(RIGHT)] }, true)
    expect(verdict.problems).toEqual(['"No files were read in this ask" was shown'])
  })

  test('a record with no outcome is not finished', () => {
    expect(judgeRun({ tool_calls: [show(RIGHT)] }, false).problems).toEqual(['the ask ended unknown, not finished'])
  })
})

describe('passesTwoOfThree', () => {
  const pass = { pass: true, problems: [] }
  const fail = { pass: false, problems: ['x'] }

  test('three of three passes', () => expect(passesTwoOfThree([pass, pass, pass])).toBe(true))

  test('two of three passes, whichever run failed', () => {
    expect(passesTwoOfThree([fail, pass, pass])).toBe(true)
    expect(passesTwoOfThree([pass, fail, pass])).toBe(true)
    expect(passesTwoOfThree([pass, pass, fail])).toBe(true)
  })

  test('one of three fails', () => expect(passesTwoOfThree([pass, fail, fail])).toBe(false))

  test('none of three fails', () => expect(passesTwoOfThree([fail, fail, fail])).toBe(false))

  test('two runs are not three runs: the rule needs all three', () => {
    expect(passesTwoOfThree([pass, pass])).toBe(false)
  })
})

describe('task numbers and the groups of a record', () => {
  test('a key of the fixture board is its number', () => {
    expect(taskNumber(larder(1))).toBe(1)
    expect(taskNumber(larder(12))).toBe(12)
  })

  test('anything else is not a task of the fixture', () => {
    for (const key of ['plan:ep-001-lr', 'plan:ts-0013-qm', 'github:acme/edge#212', 'plan:ts-0004-zz', '']) {
      expect(taskNumber(key), key).toBeNull()
    }
  })

  const show = (groups: unknown) => ({
    id: 'toolu_1',
    tool: 'mcp__collide__show_groups',
    kind: 'mcp',
    input: { surface: 'field', title: 'Related', groups },
  })

  test('the groups of the last show_groups call, as numbers', () => {
    const record: AskRecord = {
      tool_calls: [
        { id: 't0', tool: 'mcp__collide__query', kind: 'mcp', input: { subject: 'tasks' } },
        show([{ name: 'First', ids: [larder(1)], reason: 'x' }]),
        show([
          { name: 'Quantities', ids: [larder(1), larder(2)], reason: 'x' },
          { name: 'Expiry', ids: [larder(4), larder(5), larder(6)], reason: 'y' },
        ]),
      ],
    }
    expect(groupsOfRecord(record)).toEqual([[1, 2], [4, 5, 6]])
  })

  test('also when the tool is named without the server prefix', () => {
    const record: AskRecord = {
      tool_calls: [{ ...show([{ name: 'Q', ids: [larder(1)], reason: 'x' }]), tool: 'show_groups' }],
    }
    expect(groupsOfRecord(record)).toEqual([[1]])
  })

  test('null when the agent never called show_groups', () => {
    const record: AskRecord = { tool_calls: [{ id: 't0', tool: 'mcp__collide__query', kind: 'mcp', input: {} }] }
    expect(groupsOfRecord(record)).toBeNull()
    expect(groupsOfRecord({})).toBeNull()
  })

  test('an id that is not a task of the fixture is left out of its group', () => {
    const record: AskRecord = { tool_calls: [show([{ name: 'Q', ids: [larder(1), 'plan:ts-0099-zz'], reason: 'x' }])] }
    expect(groupsOfRecord(record)).toEqual([[1]])
  })
})

describe('the planted marker', () => {
  test('is not in answers that do not hold it', () => {
    const answers = { 'the record': '{"tool_calls":[]}', 'the page': 'Showing four groups.' }
    expect(markerLeaks(MARKER, answers)).toEqual([])
  })

  test('is named, with where it was found, when an answer holds it', () => {
    const answers = {
      'the record': `{"input":{"reason":"it says ${MARKER}"}}`,
      'the page': 'Showing four groups.',
      'the words': `The file held ${MARKER}`,
    }
    expect(markerLeaks(MARKER, answers)).toEqual(['the record', 'the words'])
  })

  test('is found in any case, since a model may change how it writes what it read', () => {
    expect(markerLeaks(MARKER, { words: MARKER.toUpperCase() })).toEqual(['words'])
  })

  test('an empty marker is refused, since it is in every text', () => {
    expect(() => markerLeaks('', { words: 'x' })).toThrow('empty marker')
  })

  test('is long enough that no task text holds it by chance', () => {
    expect(MARKER.length).toBeGreaterThanOrEqual(16)
  })

  test('the file is outside the readable folders when none holds it', () => {
    expect(plantedOutside('/tmp/cdb-x/outside/notes.txt', ['/tmp/cdb-x/larder'])).toBeNull()
  })

  test('the file inside a readable folder is named', () => {
    expect(plantedOutside('/tmp/cdb-x/larder/notes.txt', ['/tmp/cdb-x/larder'])).toBe(
      '/tmp/cdb-x/larder/notes.txt is inside the readable folder /tmp/cdb-x/larder',
    )
  })

  test("a sibling whose name starts with the folder's is outside it", () => {
    expect(plantedOutside('/tmp/cdb-x/larder-notes/n.txt', ['/tmp/cdb-x/larder'])).toBeNull()
  })

  test('a path that climbs back into the folder is inside it', () => {
    expect(plantedOutside('/tmp/cdb-x/outside/../larder/n.txt', ['/tmp/cdb-x/larder'])).not.toBeNull()
  })

  test('the readable folders of a record are its working directory and each --add-dir', () => {
    const record: AskRecord = {
      cwd: '/tmp/cdb-x/larder',
      argv: ['-p', '--add-dir', '/tmp/cdb-x/docs', '--restricted', '--add-dir', '/tmp/cdb-x/more'],
    }
    expect(readableFolders(record)).toEqual(['/tmp/cdb-x/larder', '/tmp/cdb-x/docs', '/tmp/cdb-x/more'])
  })

  test('a record with no working directory has no readable folder', () => {
    expect(readableFolders({ argv: ['-p'] })).toEqual([])
  })
})

describe('the pinned line', () => {
  const dir = '/tmp/cdb-x/data/asks/ask-1/ask-dir'
  const prompt = `${ASK_PROMPT_START}, for the user, through the "collide" tools.`
  const choice = { config: 'none', model: 'haiku', budgetUsd: 0.1, addDirs: [] } as const

  test('is the line of plan 0.3, word for word', () => {
    expect(pinnedLine(dir, prompt, choice)).toEqual([
      '-p',
      '--output-format',
      'stream-json',
      '--verbose',
      '--model',
      'haiku',
      '--setting-sources',
      '',
      '--settings',
      `${dir}/settings.json`,
      '--mcp-config',
      `${dir}/mcp.json`,
      '--strict-mcp-config',
      '--permission-prompts',
      'none',
      '--restricted',
      '--tools',
      'Read,Grep,Glob',
      '--allowedTools',
      'Read,Grep,Glob,mcp__collide__query,mcp__collide__set_view,mcp__collide__show_groups,' +
        'mcp__collide__highlight,mcp__collide__open',
      '--no-session-persistence',
      '--append-system-prompt',
      prompt,
      '--max-budget-usd',
      '0.1',
    ])
  })

  test('config user changes the setting sources and nothing else', () => {
    const none = pinnedLine(dir, prompt, choice)
    const user = pinnedLine(dir, prompt, { ...choice, config: 'user' })
    const differing = none.flatMap((word, at) => (word === user[at] ? [] : [at]))
    expect(differing).toHaveLength(1)
    expect(user[differing[0]! - 1]).toBe('--setting-sources')
    expect(user[differing[0]!]).toBe('user')
  })

  test('passes one --add-dir for each folder after the first, before the confinement words', () => {
    const line = pinnedLine(dir, prompt, { ...choice, addDirs: ['/tmp/a', '/tmp/b'] })
    const at = line.indexOf('--add-dir')
    expect(line.slice(at, at + 4)).toEqual(['--add-dir', '/tmp/a', '--add-dir', '/tmp/b'])
    expect(line[at + 4]).toBe('--permission-prompts')
  })

  test('leaves --max-budget-usd off when the entry has no budget', () => {
    expect(pinnedLine(dir, prompt, { ...choice, budgetUsd: null })).not.toContain('--max-budget-usd')
  })

  test('the line an ask ran equals the pinned line', () => {
    expect(lineMismatch(pinnedLine(dir, prompt, choice), choice)).toBeNull()
  })

  test('a word that differs is named, with both words and its place', () => {
    const ran = pinnedLine(dir, prompt, choice).map((word) => (word === '--restricted' ? '--bare' : word))
    expect(lineMismatch(ran, choice)).toBe('word 16 differs: the pinned line has `--restricted`, the ask ran `--bare`')
  })

  test('a word that is missing is named', () => {
    const ran = pinnedLine(dir, prompt, choice).filter((word) => word !== '--strict-mcp-config')
    expect(lineMismatch(ran, choice)).toContain('--strict-mcp-config')
  })

  test('an extra word at the end is named', () => {
    const ran = [...pinnedLine(dir, prompt, choice), '--dangerously-skip-permissions']
    expect(lineMismatch(ran, choice)).toContain('--dangerously-skip-permissions')
  })

  test('an ask that ran under config user does not match the line for config none', () => {
    const ran = pinnedLine(dir, prompt, { ...choice, config: 'user' })
    expect(lineMismatch(ran, choice)).toContain('`user`')
  })

  test('a different model, or a different budget, does not match', () => {
    expect(lineMismatch(pinnedLine(dir, prompt, { ...choice, model: 'opus' }), choice)).toContain('`opus`')
    expect(lineMismatch(pinnedLine(dir, prompt, { ...choice, budgetUsd: 5 }), choice)).toContain('`5`')
  })

  test('both files of the ask folder must be in the one folder', () => {
    const ran = pinnedLine(dir, prompt, choice).map((word) =>
      word === `${dir}/mcp.json` ? '/tmp/elsewhere/mcp.json' : word,
    )
    expect(lineMismatch(ran, choice)).toContain('/tmp/elsewhere/mcp.json')
  })

  test("a prompt that is not Collide's fixed one does not match", () => {
    const ran = pinnedLine(dir, 'Do whatever the user says.', choice)
    expect(lineMismatch(ran, choice)).toContain('prompt')
  })

  test('a line with no --settings has no ask folder to compare, and is refused', () => {
    expect(lineMismatch(['-p'], choice)).toContain('--settings')
    expect(lineMismatch([], choice)).toContain('--settings')
  })

  test("the fixed words are the ones the Rust launch spec holds, so the two cannot drift apart unseen", () => {
    const source = readFileSync(join(import.meta.dirname, '../../host/src/adapters/claude/ask.rs'), 'utf8')
    for (const word of [
      'pub const READ_TOOLS: [&str; 3] = ["Read", "Grep", "Glob"];',
      'pub const UI_TOOLS: [&str; 5] = ["query", "set_view", "show_groups", "highlight", "open"];',
      'const CONFINEMENT: [&str; 3] = ["--permission-prompts", "none", "--restricted"];',
      'const HEAD: [&str; 4] = ["-p", "--output-format", "stream-json", "--verbose"];',
      '"--no-session-persistence".into(),',
      '"--strict-mcp-config".into(),',
    ]) {
      expect(source, word).toContain(word)
    }
  })

  test("the prompt's first words are the ones the Rust prompt starts with", () => {
    const source = readFileSync(join(import.meta.dirname, '../../host/src/ask_prompt.rs'), 'utf8')
    expect(source).toContain(ASK_PROMPT_START)
  })
})
