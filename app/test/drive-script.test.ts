import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer, type Server } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, test } from 'vitest'
import {
  DRIVE_FILE,
  DriveError,
  callDrive,
  driveFileIfAny,
  parseDriveArgs,
  readDriveFile,
  renderSnapshot,
} from '../../scripts/drive-lib.ts'

// `pnpm drive` (ts-0225-sz): its arguments, the drive file, the call, and the snapshot as text.

const made: string[] = []
const servers: Server[] = []
afterEach(async () => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true })
  for (const server of servers.splice(0)) await new Promise((done) => server.close(done))
})

const ROOT = '/tmp/look.abc123'

describe('parseDriveArgs', () => {
  test('reads the root, the method and the params', () => {
    const args = parseDriveArgs(['--root', ROOT, 'click', '{"role":"button","name":"Ask"}'], {})
    expect(args).toEqual({ root: ROOT, method: 'drive.click', params: { role: 'button', name: 'Ask' } })
  })

  test('the method with its prefix is the same method, and no params are an empty object', () => {
    const args = parseDriveArgs(['--root', ROOT, 'drive.snapshot'], {})
    expect(args).toMatchObject({ method: 'drive.snapshot', params: {} })
  })

  test('the root may come from COLLIDE_DAEMON_ROOT, and the flag wins', () => {
    expect(parseDriveArgs(['snapshot'], { COLLIDE_DAEMON_ROOT: ROOT }).root).toBe(ROOT)
    expect(parseDriveArgs(['--root', '/tmp/other', 'snapshot'], { COLLIDE_DAEMON_ROOT: ROOT }).root).toBe('/tmp/other')
  })

  test.each([
    [[], 'there is no method'],
    [['snapshot'], 'there is no root'],
    [['--root', 'relative', 'snapshot'], 'not an absolute path'],
    [['--root', ROOT, 'click', '{not json}'], 'not JSON'],
    [['--root', ROOT, 'click', '{}', 'extra'], 'one JSON text'],
  ])('%j is refused', (argv, message) => {
    expect(() => parseDriveArgs(argv as string[], {})).toThrow(message)
  })
})

describe('readDriveFile', () => {
  test('gives the port and the token below the run folder', () => {
    const root = mkdtempSync(join(tmpdir(), 'drive-script-'))
    made.push(root)
    mkdirSync(join(root, 'run'))
    writeFileSync(join(root, 'run', DRIVE_FILE), '{"port":4321,"token":"abc"}')
    expect(readDriveFile(root)).toEqual({ port: 4321, token: 'abc' })
  })

  test('a root with no file says how to start the app', () => {
    const root = mkdtempSync(join(tmpdir(), 'drive-script-'))
    made.push(root)
    expect(() => readDriveFile(root)).toThrow('pnpm look start --app')
  })

  test('the file name is the one the app writes', () => {
    const rust = readFileSync(join(import.meta.dirname, '..', 'src-tauri', 'src', 'drive.rs'), 'utf8')
    expect(rust).toContain(`pub const FILE_NAME: &str = "${DRIVE_FILE}";`)
  })
})

describe('driveFileIfAny', () => {
  test('is null for a root whose app wrote no file, or quit and took it away', () => {
    const root = mkdtempSync(join(tmpdir(), 'drive-script-'))
    made.push(root)
    expect(driveFileIfAny(root)).toBeNull()
  })

  test('gives the port and the token when the file is there', () => {
    const root = mkdtempSync(join(tmpdir(), 'drive-script-'))
    made.push(root)
    mkdirSync(join(root, 'run'))
    writeFileSync(join(root, 'run', DRIVE_FILE), '{"port":4321,"token":"abc"}')
    expect(driveFileIfAny(root)).toEqual({ port: 4321, token: 'abc' })
  })

  test('a file that is there but holds no port is still refused', () => {
    const root = mkdtempSync(join(tmpdir(), 'drive-script-'))
    made.push(root)
    mkdirSync(join(root, 'run'))
    writeFileSync(join(root, 'run', DRIVE_FILE), '{"token":"abc"}')
    expect(() => driveFileIfAny(root)).toThrow('does not hold a port and a token')
  })
})

/** A loopback server that answers as the channel does, and keeps what it was sent. */
async function channel(answer: object, status = 200) {
  const seen: { path?: string; auth?: string; body?: unknown } = {}
  const server = createServer((request, response) => {
    let text = ''
    request.on('data', (chunk) => (text += chunk))
    request.on('end', () => {
      seen.path = request.url
      seen.auth = request.headers.authorization
      seen.body = JSON.parse(text)
      response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(answer))
    })
  })
  servers.push(server)
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  const port = (server.address() as { port: number }).port
  return { file: { port, token: 'secret' }, seen }
}

describe('callDrive', () => {
  test('posts a JSON-RPC request to /rpc with the bearer token and gives the result', async () => {
    const { file, seen } = await channel({ jsonrpc: '2.0', id: 1, result: { ok: true } })
    expect(await callDrive(file, 'drive.click', { ref: 'e1' })).toEqual({ ok: true })
    expect(seen.path).toBe('/rpc')
    expect(seen.auth).toBe('Bearer secret')
    expect(seen.body).toEqual({ jsonrpc: '2.0', id: 1, method: 'drive.click', params: { ref: 'e1' } })
  })

  test('an error answer is a DriveError with its code, message and data', async () => {
    const { file } = await channel({
      jsonrpc: '2.0',
      id: 1,
      error: { code: -32021, message: 'nothing visible matches role button', data: { kind: 'no_match' } },
    })
    const failure = await callDrive(file, 'drive.click', {}).catch((error: unknown) => error)
    expect(failure).toBeInstanceOf(DriveError)
    expect(failure).toMatchObject({ code: -32021, data: { kind: 'no_match' } })
    expect((failure as Error).message).toContain('nothing visible matches')
  })

  test('an answer that is not JSON says its status', async () => {
    const server = createServer((_request, response) => response.writeHead(401).end('no'))
    servers.push(server)
    await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
    const port = (server.address() as { port: number }).port
    await expect(callDrive({ port, token: 'x' }, 'drive.snapshot', {})).rejects.toThrow('answered 401')
  })
})

describe('renderSnapshot', () => {
  test('writes a line a node, indented a level for each parent, with the name, ref, state, value and test id', () => {
    const text = renderSnapshot({
      role: 'page',
      children: [
        {
          role: 'form',
          name: 'Ask form',
          ref: 'e1',
          children: [
            { role: 'textbox', name: 'Ask', ref: 'e2', value: 'show it', state: ['focused'] },
            { role: 'button', name: 'Send', ref: 'e3', state: ['disabled'], testid: 'send' },
            { role: 'text', text: 'Saved' },
          ],
        },
      ],
    })
    expect(text).toBe(
      [
        'page',
        '  form "Ask form" e1',
        '    textbox "Ask" e2 [focused] value="show it"',
        '    button "Send" e3 [disabled] #send',
        '    text "Saved"',
        '',
      ].join('\n'),
    )
  })
})
