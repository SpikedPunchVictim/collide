// A provider of a global source, for the daemon's source tests (ts-0170-gh): protocol v0 over stdio, run as
// `node providers/<source>.mjs`. A test copies this file into a fixture repo's pack and fills in the word below.
// It declares `scope: global`, so its tasks have one state and it writes into no checkout: the way GitHub's would.
//
//   __SOURCE__  the source's name
//
// On `initialize` it appends a line with its pid to `started` in its data folder (`COLLIDE_PACK_DATA`), so a test can
// count the starts, and writes the params it was given to `init.json` there.
//
// `list` gives two tasks for each repo of `board.repos` (`<source>:<owner>-<repo>-1` and `-2`), so a test sees which
// repos the provider was started with. `get` of `echo` is a task whose `fields` hold those params.
//
// `apply` appends the params it got, as one JSON line, to `applies.jsonl` in the data folder, so a test sees whether
// it was given a `checkout`. It answers `ok` for any op, with a task that names no checkout.
import { appendFileSync, writeFileSync } from 'node:fs'
import { createInterface } from 'node:readline'

const SOURCE = '__SOURCE__'
const DATA = process.env.COLLIDE_PACK_DATA

let init = null

const say = (message) => process.stdout.write(`${JSON.stringify(message)}\n`)
const state = (status = 'todo', category = 'ready') => ({ status, category })
const task = (id, fields = {}) => ({
  key: `${SOURCE}:${id}`,
  id,
  title: `A task of ${id}`,
  state: state(),
  version: 'v1',
  fields,
})

const initializeResult = () => ({
  scope: 'global',
  idPattern: '^[a-z0-9-]+$',
  shortIdPattern: '^[a-z0-9-]+$',
  statuses: [
    { name: 'todo', category: 'ready' },
    { name: 'doing', category: 'active' },
  ],
  ops: [{ name: 'setStatus' }],
  capabilities: { watch: false, preview: false },
})

const slug = (repo) => repo.replace('/', '-').toLowerCase()

const list = () => {
  const repos = init?.board?.repos ?? []
  const tasks = repos.flatMap((repo) => [task(`${slug(repo)}-1`), task(`${slug(repo)}-2`)])
  return { tasks, collections: [], invalid: [] }
}

const get = (params) => {
  if (params.id === 'echo') return { task: task('echo', { init, pid: process.pid }) }
  return { task: task(params.id) }
}

const apply = (params) => {
  appendFileSync(`${DATA}/applies.jsonl`, `${JSON.stringify(params)}\n`)
  const id = params.id ?? 'echo'
  const effect = { key: `${SOURCE}:${id}`, version: 'v2', from: state(), to: state('doing', 'active') }
  return { outcome: 'ok', task: { ...task(id), version: 'v2' }, version: 'v2', files: [], items: [effect] }
}

const answer = (method, params) => {
  switch (method) {
    case 'initialize':
      init = params
      appendFileSync(`${DATA}/started`, `${process.pid}\n`)
      writeFileSync(`${DATA}/init.json`, JSON.stringify(params))
      return [initializeResult(), null]
    case 'list':
      return [list(), null]
    case 'get':
      return [get(params), null]
    case 'apply':
      return [apply(params), null]
    default:
      return [null, { code: -32601, message: `Method not found: ${method}` }]
  }
}

createInterface({ input: process.stdin }).on('line', (line) => {
  if (!line.trim()) return
  const { id, method, params = {} } = JSON.parse(line)
  const [result, error] = answer(method, params)
  say(error ? { jsonrpc: '2.0', id, error } : { jsonrpc: '2.0', id, result })
})
