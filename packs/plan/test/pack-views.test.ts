import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { parse } from 'yaml'

// The views the plan pack declares in `pack.yaml` (0.10, Views). The expressions run in Rust, where the daemon tests
// list each over a board; here the manifest is read as the pack loader reads it, and holds the names and the fields.

interface ViewDecl {
  name: string
  description?: string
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

  // The view menu shows the line beside the view (ts-0283-ej); the core caps it at 200 characters.
  test('each has a line in words, on one line, of at most 200 characters', () => {
    for (const [key, view] of Object.entries(manifest.views)) {
      expect(view.description, key).toBeTruthy()
      expect(view.description!.length, key).toBeLessThanOrEqual(200)
      expect(view.description, key).not.toContain('\n')
    }
  })

  test.each([
    ['waiting-on-me', 'In review, and waiting on you'],
    ['reopened', 'Moved out of done, with the reason'],
    ['superseded', 'Replaced by another item'],
    ['done-with-carries', 'Done, and work it carries is still open'],
  ])('%s says "%s", as the board mock draws it', (key, line) => {
    expect(manifest.views[key]?.description).toBe(line)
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
