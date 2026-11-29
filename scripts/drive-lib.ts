// The plain parts of `scripts/drive.ts` (ts-0225-sz): its arguments, the drive file, the call to the dev drive channel
// and the compact text of a snapshot. `pnpm drive <method> [json]` operates the dev app's window that
// `pnpm look start --app` started; see `app/src-tauri/src/drive.rs` for the channel. Nothing here starts a process.
// Vitest tests it (`app/test/drive-script.test.ts`). It stays within what Node runs as it is (no enums, no parameter
// properties), because `node scripts/drive.ts` runs it without a build.
import { readFileSync } from 'node:fs'
import { isAbsolute, join } from 'node:path'
import { parseArgs as nodeParseArgs } from 'node:util'

/** The file name below `<root>/run`, as `FILE_NAME` of `app/src-tauri/src/drive.rs`. A test fails when they differ. */
export const DRIVE_FILE = 'drive.json'

export interface DriveFile {
  port: number
  token: string
}

export interface DriveArgs {
  root: string
  method: string
  params: unknown
}

const USAGE =
  'use: pnpm drive [--root <dir>] <method> [<json params>]. The root is the folder `pnpm look start --app` printed, ' +
  'or COLLIDE_DAEMON_ROOT. Methods: snapshot, click, type, key, wait_for, menu, screenshot, console, reload, quit'

/** Reads the command line. `snapshot` and `drive.snapshot` are the same method. */
export function parseDriveArgs(argv: readonly string[], env: NodeJS.ProcessEnv): DriveArgs {
  const { values, positionals } = nodeParseArgs({
    args: [...argv],
    allowPositionals: true,
    strict: true,
    options: { root: { type: 'string' } },
  })
  const [name, text, ...rest] = positionals
  if (name === undefined) throw new Error(`there is no method. ${USAGE}`)
  if (rest.length > 0) throw new Error(`there is one JSON text for the params, in quotes. ${USAGE}`)
  const root = values.root ?? env.COLLIDE_DAEMON_ROOT ?? ''
  if (root === '') throw new Error(`there is no root: give --root or set COLLIDE_DAEMON_ROOT. ${USAGE}`)
  if (!isAbsolute(root)) throw new Error(`the root ${root} is not an absolute path`)
  const method = name.startsWith('drive.') ? name : `drive.${name}`
  let params: unknown = {}
  if (text !== undefined) {
    try {
      params = JSON.parse(text)
    } catch (failure) {
      throw new Error(`the params are not JSON: ${failure instanceof Error ? failure.message : String(failure)}`)
    }
  }
  return { root, method, params }
}

/** The port and token the app wrote below `<root>/run`. The error says what to start when there is none. */
export function readDriveFile(root: string): DriveFile {
  const found = driveFileIfAny(root)
  if (found === null) {
    throw new Error(
      `${join(root, 'run', DRIVE_FILE)} is not there: the dev app is not running over this root, or was not built ` +
        'with the drive. Start it with `pnpm look start --app`.',
    )
  }
  return found
}

/**
 * The port and token below `<root>/run`, or null when there is no file: the app never wrote one, or it quit and took
 * it away (`drive.quit`). A file that is there and is not a drive file is still refused.
 */
export function driveFileIfAny(root: string): DriveFile | null {
  const file = join(root, 'run', DRIVE_FILE)
  let text: string
  try {
    text = readFileSync(file, 'utf8')
  } catch {
    return null
  }
  const parsed = JSON.parse(text) as Partial<DriveFile>
  if (typeof parsed.port !== 'number' || typeof parsed.token !== 'string') {
    throw new Error(`${file} does not hold a port and a token`)
  }
  return { port: parsed.port, token: parsed.token }
}

/** A JSON-RPC error the channel answered with. */
export class DriveError extends Error {
  code: number
  data: unknown
  constructor(code: number, message: string, data: unknown) {
    super(message)
    this.name = 'DriveError'
    this.code = code
    this.data = data
  }
}

/** One call of the channel. Resolves with the result; rejects with a `DriveError` for an answer that is an error. */
export async function callDrive(file: DriveFile, method: string, params: unknown, id = 1): Promise<unknown> {
  const answer = await fetch(`http://127.0.0.1:${file.port}/rpc`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', authorization: `Bearer ${file.token}` },
    body: JSON.stringify({ jsonrpc: '2.0', id, method, params }),
  })
  const text = await answer.text()
  let body: { result?: unknown; error?: { code: number; message: string; data?: unknown } }
  try {
    body = JSON.parse(text)
  } catch {
    throw new Error(`the channel answered ${answer.status} with: ${text.slice(0, 200)}`)
  }
  if (body.error !== undefined) throw new DriveError(body.error.code, body.error.message, body.error.data)
  return body.result
}

interface Node {
  ref?: string
  role: string
  name?: string
  text?: string
  value?: string
  state?: string[]
  testid?: string
  children?: Node[]
}

/**
 * A snapshot as text, one node a line, two spaces for each level: `role "name" ref [state] value="…" #testid`. A text
 * node is `text "…"`. The boxes are not in the text: they are in the JSON that the method itself gives.
 */
export function renderSnapshot(tree: Node): string {
  const lines: string[] = []
  const walk = (node: Node, depth: number) => {
    const parts: string[] = [node.role]
    if (node.role === 'text') parts.push(JSON.stringify(node.text ?? ''))
    else if (node.name !== undefined) parts.push(JSON.stringify(node.name))
    if (node.ref !== undefined) parts.push(node.ref)
    if (node.state !== undefined) parts.push(`[${node.state.join(' ')}]`)
    if (node.value !== undefined) parts.push(`value=${JSON.stringify(node.value)}`)
    if (node.testid !== undefined) parts.push(`#${node.testid}`)
    lines.push(`${'  '.repeat(depth)}${parts.join(' ')}`)
    for (const child of node.children ?? []) walk(child, depth + 1)
  }
  walk(tree, 0)
  return `${lines.join('\n')}\n`
}
