import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { parse } from 'yaml'

// The views the plan pack declares in `pack.yaml` (0.10, Views). The expressions run in Rust, where the daemon tests
// list each over a board; here the manifest is read as the pack loader reads it, and holds the names and the fields.

interface ViewDecl {
  name: string
  where?: string
  queue?: boolean
}

const manifest = parse(readFileSync(join(import.meta.dirname, '..', 'pack.yaml'), 'utf8')) as {
  views: Record<string, ViewDecl>
}

describe('the views of pack.yaml', () => {
  test('are the three older ones and the four of the task flow, each named by its key', () => {
    expect(Object.keys(manifest.views).sort()).toEqual([
      'decisions-needed',
      'done-with-carries',
      'follow-ups',
      'reopened',
      'spikes',
      'superseded',
      'waiting-on-me',
    ])
    for (const [key, view] of Object.entries(manifest.views)) expect(view.name).toBe(key)
  })

  test('only decisions-needed feeds a queue lane', () => {
    const queued = Object.entries(manifest.views).filter(([, view]) => view.queue === true)
    expect(queued.map(([key]) => key)).toEqual(['decisions-needed'])
  })

  test.each([
    ['waiting-on-me', ["category == 'review'", "fields.waiting == 'person'"]],
    ['reopened', ["category != 'done'", "fields.moved_from == 'done'"]],
    ['superseded', ["'superseded_by' in fields"]],
    ['done-with-carries', ["category == 'done'", 'fields.open_carries > 0']],
  ])('%s reads its fields, each after a guard that the field is there', (key, parts) => {
    const where = (manifest.views[key]?.where ?? '').replace(/\s+/g, ' ')
    for (const part of parts) expect(where).toContain(part)
    for (const field of where.match(/fields\.[a-z_]+/g) ?? []) {
      expect(where).toContain(`'${field.slice('fields.'.length)}' in fields`)
    }
  })
})
