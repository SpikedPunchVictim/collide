import { mkdtempSync, openSync, closeSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { rename } from '../src/rename.ts'

let folder = ''
beforeEach(() => {
  folder = mkdtempSync(join(tmpdir(), 'plan-pack-rename-'))
})
afterEach(() => rmSync(folder, { recursive: true, force: true }))

test('a file that is open for a moment is replaced', async () => {
  const [from, to] = [join(folder, 'from'), join(folder, 'to')]
  writeFileSync(from, 'new')
  writeFileSync(to, 'old')
  const reader = openSync(to, 'r')
  setTimeout(() => closeSync(reader), 100)
  await rename(from, to)
  expect(readFileSync(to, 'utf8')).toBe('new')
})

test('a file that is not there is an error at once', async () => {
  const started = Date.now()
  await expect(rename(join(folder, 'none'), join(folder, 'to'))).rejects.toMatchObject({ code: 'ENOENT' })
  expect(Date.now() - started).toBeLessThan(1_000)
})
