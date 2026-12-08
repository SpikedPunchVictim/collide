import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { GhError, readToken } from '../src/gh.ts'
import { FAKE_TOKEN, writeFakeGh } from './support/fake-gh.ts'
import type { FakeGh } from './support/fake-gh.ts'

let folder = ''
let gh: FakeGh
/** The environment the provider would have: the fake `gh` first, then the system's own tools. */
let env: NodeJS.ProcessEnv

beforeEach(() => {
  folder = mkdtempSync(join(tmpdir(), 'github-gh-'))
  gh = writeFakeGh(folder, ['octocat', 'hubot'])
  env = { PATH: `${gh.bin}:/usr/bin:/bin` }
})

afterEach(() => rmSync(folder, { recursive: true, force: true }))

const failure = async (run: Promise<unknown>): Promise<GhError> => {
  const error = await run.then(
    () => undefined,
    (thrown: unknown) => thrown,
  )
  expect(error).toBeInstanceOf(GhError)
  return error as GhError
}

test('with an account the token is read with --user and that account', async () => {
  expect(await readToken({ account: 'hubot', env })).toBe(FAKE_TOKEN)
  expect(gh.calls()).toEqual(['auth token --user hubot'])
})

test('with no account the token is read for the account gh has active, without --user', async () => {
  expect(await readToken({ account: null, env })).toBe(FAKE_TOKEN)
  expect(await readToken({ account: '', env })).toBe(FAKE_TOKEN)
  expect(gh.calls()).toEqual(['auth token', 'auth token'])
})

test('an unknown account fails with the sign-in words for that account', async () => {
  const error = await failure(readToken({ account: 'nobody', env }))
  expect(error.kind).toBe('signed_out')
  expect(error.message).toContain('run `gh auth login`')
  expect(error.message).toContain('nobody')
})

test('a signed-out gh fails with the sign-in words', async () => {
  gh.setMode('expired')
  const error = await failure(readToken({ account: null, env }))
  expect(error.kind).toBe('signed_out')
  expect(error.message).toContain('run `gh auth login`')
})

test('a gh that is not on the PATH fails with the install words', async () => {
  const error = await failure(readToken({ account: null, env: { PATH: folder } }))
  expect(error.kind).toBe('not_installed')
  expect(error.message).toContain('install `gh`')
})

test('the token is in no error text, even when gh writes it to stderr', async () => {
  gh.setMode('leaky')
  const error = await failure(readToken({ account: 'octocat', env }))
  expect(error.message).not.toContain(FAKE_TOKEN)
  expect(error.stack ?? '').not.toContain(FAKE_TOKEN)
})

test('an account that is not a login name is refused before any gh runs', async () => {
  const error = await failure(readToken({ account: '--hostname evil.example', env }))
  expect(error.kind).toBe('bad_account')
  expect(gh.calls()).toEqual([])
})
