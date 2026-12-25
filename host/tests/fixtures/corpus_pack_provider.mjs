// A provider of a repo pack, for the corpus tests (ts-0116-wh): protocol v0 over stdio, run as
// `node providers/<source>.mjs`. A test copies this file into a fixture repo's pack and fills in the words below.
// It is a ref-scoped source over files: each `tasks/**/*.json` of a checkout is one task, so a test makes, edits and
// removes tasks with plain file writes, in as many checkouts as it likes.
//
//   __SOURCE__  the source's name
//   __WATCH__   `true` or `false`: whether `initialize` declares the `watch` capability
//   __PAGE__    how many files one page of `list` reads
//
// A task file is `{ "short": "12", "title": "...", "status": "todo", "version": "v1", "kind": "task" }`, and its key is
// `<source>:<short>`. A file that is not JSON, or has no `short`, is an invalid item in `list`. It may also have
// `labels` (strings), `collections` (ids) and `links` (`[{ "type": "blocked-by", "to": "41" }]`), which a view reads,
// and `features` (`[{ "id": "F1", "title": "...", "section": "", "summary": "" }]`) on a proposal, and
// `partProblems` (`[{ "part": "claims", "line": 12, "reason": "..." }]`), which a view counts. `initialize`
// declares `blocked-by` and `covers`, a link to a feature (`"to": "10#F1"`), each with the label of its other end.
//
// The data folder (`COLLIDE_PACK_DATA`) is the test's way in and out:
//   started       a line with the pid for each `initialize`
//   init.json     the params of the last `initialize` (the settings the provider was started with)
//   calls.log     a line for each `list` (`list <checkout> <cursor>`), `get` (`get <checkout> <id>`) and `watch`
//                 (`watch <json>`)
//   notify.jsonl  each line a test appends is sent to the daemon as a notification, `{ "method", "params" }`
//   hold-list     while it exists, `list` waits (30 s at most) before it answers
//   holding       made by a `list` that starts to wait for `hold-list`, so a test knows one is in flight
//   fail-list     when it exists, `list` answers a JSON-RPC error; with text in it, only for a checkout whose path
//                 ends with that text
//   die-on-list   when it exists, `list` ends the process with no reply
//   fail-get      when it exists, `get` answers a JSON-RPC error
//   redeclare-on-start  when it exists, each `initialize` is followed at once by a `source.redeclare` notification
//   declare.json  when it exists at `initialize`, JSON that replaces keys of the answer, as the `declare` setting
//                 does and over it: a test changes what the next start declares without changing the settings
//
// The pack setting `declare`, when it has a value, is JSON that replaces keys of `initialize`'s answer (`statuses`,
// `fields`, `categoryStatus`), and a status it declares has the category it gives.
import { appendFileSync, existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { createInterface } from 'node:readline'

const SOURCE = '__SOURCE__'
const WATCH = __WATCH__
const PAGE = __PAGE__
const DATA = process.env.COLLIDE_PACK_DATA

let init = null

const say = (message) => process.stdout.write(`${JSON.stringify(message)}\n`)
const log = (line) => appendFileSync(join(DATA, 'calls.log'), `${line}\n`)

const CATEGORY = { todo: 'ready', doing: 'active', done: 'done' }
// A test that wants another declaration gives the pack's `declare` setting: JSON for the keys of `initialize`'s answer
// to replace (`statuses`, `fields`, `categoryStatus`). A status it declares has the category it gives.
const declared = () => ({
  ...(init?.config?.declare ? JSON.parse(init.config.declare) : {}),
  ...(existsSync(join(DATA, 'declare.json')) ? JSON.parse(readFileSync(join(DATA, 'declare.json'), 'utf8')) : {}),
})
const categoryOf = (status) =>
  declared().statuses?.find((one) => one.name === status)?.category ?? CATEGORY[status] ?? 'backlog'
const state = (status) => ({ status, category: categoryOf(status) })

const files = (checkout) => {
  const out = []
  const walk = (dir) => {
    let names = []
    try {
      names = readdirSync(dir).sort()
    } catch {
      return
    }
    for (const name of names) {
      const path = join(dir, name)
      if (statSync(path).isDirectory()) walk(path)
      else if (name.endsWith('.json')) out.push(path)
    }
  }
  walk(join(checkout, 'tasks'))
  return out
}

const read = (checkout, file) => {
  const path = relative(checkout, file).replaceAll('\\', '/')
  try {
    const data = JSON.parse(readFileSync(file, 'utf8'))
    if (typeof data.short !== 'string') return { invalid: { path, checkout, reason: 'no short id' } }
    const status = data.status ?? 'todo'
    const task = {
      key: `${SOURCE}:${data.short}`,
      id: data.short,
      title: data.title ?? `Task ${data.short}`,
      state: state(status),
      version: data.version ?? 'v1',
      checkout,
      path,
      fields: {},
    }
    if (data.kind) task.kind = data.kind
    if (data.labels) task.labels = data.labels
    if (data.collections) task.collections = data.collections
    if (data.links) task.links = data.links
    if (data.features) task.features = data.features
    if (data.partProblems) task.partProblems = data.partProblems
    return { task, file }
  } catch (error) {
    return { invalid: { path, checkout, reason: `not JSON: ${error.message}` } }
  }
}

const find = (checkout, id) => files(checkout).map((file) => read(checkout, file)).find((got) => got.task?.id === id)

// Blocks until `hold-list` is gone or 30 s have passed: the provider answers one line at a time, so this holds all.
const holdList = () => {
  if (existsSync(join(DATA, 'hold-list'))) writeFileSync(join(DATA, 'holding'), '')
  const until = Date.now() + 30000
  const tick = new Int32Array(new SharedArrayBuffer(4))
  while (existsSync(join(DATA, 'hold-list')) && Date.now() < until) Atomics.wait(tick, 0, 0, 20)
}

const list = (params) => {
  const checkout = params.checkout ?? init.root
  log(`list ${checkout} ${params.cursor ?? ''}`)
  holdList()
  if (existsSync(join(DATA, 'die-on-list'))) process.exit(3)
  // An empty file ends every path.
  if (existsSync(join(DATA, 'fail-list')) && checkout.endsWith(readFileSync(join(DATA, 'fail-list'), 'utf8'))) {
    return [null, { code: -32000, message: 'the list was refused' }]
  }
  const all = files(checkout)
  const from = params.cursor ? Number(params.cursor) : 0
  const page = all.slice(from, from + PAGE).map((file) => read(checkout, file))
  const result = {
    tasks: page.filter((got) => got.task).map((got) => got.task),
    collections: [],
    invalid: page.filter((got) => got.invalid).map((got) => got.invalid),
  }
  if (from + PAGE < all.length) result.nextCursor = String(from + PAGE)
  return [result, null]
}

const get = (params) => {
  const checkout = params.checkout ?? init.root
  log(`get ${checkout} ${params.id}`)
  if (existsSync(join(DATA, 'fail-get'))) return [null, { code: -32000, message: 'the get was refused' }]
  const found = find(checkout, params.id)
  if (!found) return [{}, null]
  return [{ task: { ...found.task, body: `body of ${params.id}` } }, null]
}

const apply = (params) => {
  const checkout = params.checkout ?? init.root
  const found = find(checkout, params.id)
  if (!found) return [{ outcome: 'refused', message: `no task ${params.id}` }, null]
  if (params.version && params.version !== found.task.version) {
    return [{ outcome: 'conflict', current: found.task }, null]
  }
  const data = JSON.parse(readFileSync(found.file, 'utf8'))
  const next = `v${Number(found.task.version.slice(1)) + 1}`
  const from = found.task.state
  data.status = params.args.status
  data.version = next
  writeFileSync(found.file, `${JSON.stringify(data)}\n`)
  const written = read(checkout, found.file).task
  const effect = { key: written.key, version: next, from, to: written.state }
  return [{ outcome: 'ok', task: written, version: next, files: [written.path], items: [effect] }, null]
}

const BASE = {
  scope: 'ref',
  idPattern: '^[a-z0-9-]+$',
  shortIdPattern: '^[0-9]+$',
  statuses: [
    { name: 'todo', category: 'ready' },
    { name: 'doing', category: 'active' },
    { name: 'done', category: 'done' },
  ],
  ops: [{ name: 'setStatus' }],
  links: [
    { name: 'blocked-by', dir: 'out', blocking: true, inverse: 'blocks' },
    { name: 'covers', dir: 'out', blocking: false, target: 'feature', inverse: 'covered by' },
  ],
  capabilities: { watch: WATCH, preview: false },
}

const answer = (method, params) => {
  switch (method) {
    case 'initialize':
      init = params
      // init.json first: a test that sees the start in `started` finds the settings of that start.
      writeFileSync(join(DATA, 'init.json'), JSON.stringify(params))
      appendFileSync(join(DATA, 'started'), `${process.pid}\n`)
      return [{ ...BASE, ...declared() }, null]
    case 'list':
      return list(params)
    case 'get':
      return get(params)
    case 'apply':
      return apply(params)
    case 'watch':
      log(`watch ${JSON.stringify(params.checkouts)}`)
      return [{}, null]
    default:
      return [null, { code: -32601, message: `Method not found: ${method}` }]
  }
}

createInterface({ input: process.stdin }).on('line', (line) => {
  if (!line.trim()) return
  const { id, method, params = {} } = JSON.parse(line)
  const [result, error] = answer(method, params)
  say(error ? { jsonrpc: '2.0', id, error } : { jsonrpc: '2.0', id, result })
  if (method === 'initialize' && existsSync(join(DATA, 'redeclare-on-start'))) {
    say({ jsonrpc: '2.0', method: 'source.redeclare', params: {} })
  }
})

// What a test appends to `notify.jsonl` after this process started is sent on, line by line.
const NOTIFY = join(DATA, 'notify.jsonl')
let offset = existsSync(NOTIFY) ? readFileSync(NOTIFY).lastIndexOf(10) + 1 : 0
setInterval(() => {
  if (!existsSync(NOTIFY)) return
  const bytes = readFileSync(NOTIFY)
  // Only whole lines: a line a test is still writing is read at the next tick.
  const end = bytes.lastIndexOf(10) + 1
  if (end <= offset) return
  const fresh = bytes.subarray(offset, end).toString('utf8')
  offset = end
  for (const line of fresh.split('\n')) {
    if (!line.trim()) continue
    const { method, params } = JSON.parse(line)
    say({ jsonrpc: '2.0', method, params })
  }
}, 25)
