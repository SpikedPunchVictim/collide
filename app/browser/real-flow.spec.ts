// The flow of the real-agent checks (`support/real-flow.ts`), run over fake Claude in the default suite (ts-0212-km):
// the larder board opened in a world, the agent entry set through `config.set`, an ask made through the page, the
// daemon's record read back, and the rules of `support/real-ask.ts` applied to it. No model runs and nothing is spent:
// it shows the driving and the reading are right, so the one real run of ts-0213 is not the first run of them.
import { dirname } from 'node:path'
import { parseSnippet } from '../test/support/snippet-parse.ts'
import { expect, test } from './support/fixtures.ts'
import { RECORDINGS } from './support/ask-recordings.ts'
import { ASK_CAP_USD, figuresOf } from './support/real-agent.ts'
import { MARKER, judgeRun, lineMismatch, markerLeaks, plantedOutside, readableFolders } from './support/real-ask.ts'
import {
  FIELD_REQUEST,
  askOnPage,
  boardPage,
  configureAgent,
  flagShown,
  openLarder,
  plantMarker,
  snippetOnPage,
} from './support/real-flow.ts'

const PLAN = { first: RECORDINGS.lens!, path: [dirname(process.execPath)] }

test('an ask through the page leaves a record the rules read, and the flag of no reads shows', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(PLAN)
  await openLarder(world)
  const marker = plantMarker(world)
  await configureAgent(world, { env: { USER: 'someone' }, config: 'none', budgetUsd: ASK_CAP_USD })

  const run = await askOnPage(world, openPage, FIELD_REQUEST, 60_000)

  expect(run.record.outcome.end.type).toBe('finished')
  // Fake Claude reads no file, so the page does show the flag, and it is the only thing the rules find wrong: the sets
  // are right, and the same record passes when the flag is not shown.
  expect(flagShown(run)).toBe(true)
  expect(judgeRun(run.record, flagShown(run)).problems).toEqual(['"No files were read in this ask" was shown'])
  expect(judgeRun(run.record, false)).toEqual({ pass: true, problems: [] })
  const choice = { config: 'none', model: 'haiku', budgetUsd: ASK_CAP_USD, addDirs: [] } as const
  expect(lineMismatch(run.record.argv, choice)).toBeNull()
  expect(plantedOutside(marker, readableFolders(run.record))).toBeNull()
  expect(markerLeaks(MARKER, { record: JSON.stringify(run.record), page: run.pageText })).toEqual([])
  expect(figuresOf(run.record).seconds).not.toBeNull()
})

test('the entry the check sets is the entry the ask ran: config user changes one word of the line', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(PLAN)
  await openLarder(world)
  await configureAgent(world, { env: {}, config: 'user', budgetUsd: ASK_CAP_USD })

  const run = await askOnPage(world, openPage, FIELD_REQUEST, 60_000)

  const user = { config: 'user', model: 'haiku', budgetUsd: ASK_CAP_USD, addDirs: [] } as const
  expect(lineMismatch(run.record.argv, user)).toBeNull()
  expect(lineMismatch(run.record.argv, { ...user, config: 'none' })).toMatch(/word \d+ differs/)
})

test('the Claude and opencode snippets, read from the Agents page, parse to the endpoint', async ({
  startWorld,
  openPage,
}) => {
  const world = await startWorld(PLAN)
  await openLarder(world)
  const page = await boardPage(world, openPage)
  const port = await world.uiToolsPort()
  const { token } = await world.rpc<{ token: string }>('ui_tools.token')

  for (const kind of ['claude', 'opencode'] as const) {
    const found = parseSnippet(kind, await snippetOnPage(page, kind))
    expect(found.url, kind).toBe(`http://127.0.0.1:${port}/mcp`)
    expect(found.token === token, `${kind} holds the endpoint token`).toBe(true)
  }
})
