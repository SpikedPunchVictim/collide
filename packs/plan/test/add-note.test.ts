import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, test } from 'vitest'
import { applyOp, withNote } from '../src/write.ts'

const roots: string[] = []
afterEach(() => {
  while (roots.length > 0) rmSync(roots.pop() as string, { recursive: true, force: true })
})

function makeRepo(taskFile: string, content: string): string {
  const root = mkdtempSync(join(tmpdir(), 'plan-add-note-'))
  roots.push(root)
  mkdirSync(join(root, '.collide/planning/epics/ep-001-aa-alpha/tasks'), { recursive: true })
  writeFileSync(
    join(root, '.collide/planning/epics/ep-001-aa-alpha/epic.md'),
    '---\nid: ep-001-aa\nkind: epic\ntitle: Alpha\nstatus: ready\n---\n\n## Goal\n\nAlpha.\n',
  )
  writeFileSync(join(root, taskFile), content)
  return root
}

const TASK_REL = '.collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-one.md'

describe('withNote', () => {
  test('creates Notes section when missing', () => {
    expect(withNote('## Goal\n\nShip it.\n', '- Q: Why? A: Because.', '\n')).toBe(
      '## Goal\n\nShip it.\n\n## Notes\n\n- Q: Why? A: Because.\n',
    )
  })

  test('appends to existing Notes section before next heading', () => {
    const before = '## Goal\n\nShip it.\n\n## Notes\n\nFirst note.\n\n## Linked items\n\nNone.\n'
    expect(withNote(before, 'Second note.', '\n')).toBe(
      '## Goal\n\nShip it.\n\n## Notes\n\nFirst note.\n\nSecond note.\n\n## Linked items\n\nNone.\n',
    )
  })
})

describe('addNote op', () => {
  test('appends a note to ## Notes and preserves frontmatter', async () => {
    const root = makeRepo(
      TASK_REL,
      '---\nid: ts-0001-aa\nkind: task\ntitle: One\nstatus: ready\n---\n\n## Goal\n\nBuild it.\n\n## Notes\n\nExisting.\n',
    )
    const { versionOf } = await import('../src/read-file.ts')
    const version = versionOf(readFileSync(join(root, TASK_REL)))
    const res = await applyOp(root, {
      op: 'addNote',
      id: 'ts-0001-aa',
      version,
      args: { body: 'Question: proceed?\nAnswer: yes' },
    })
    expect(res.outcome).toBe('ok')
    const written = readFileSync(join(root, TASK_REL), 'utf8')
    expect(written).toContain('status: ready\n---')
    expect(written).toContain('Existing.\n\nQuestion: proceed?\nAnswer: yes\n')
  })

  test('creates ## Notes when absent and rejects blank body', async () => {
    const root = makeRepo(
      TASK_REL,
      '---\nid: ts-0001-aa\nkind: task\ntitle: One\nstatus: ready\n---\n\n## Goal\n\nBuild it.\n',
    )
    const { versionOf } = await import('../src/read-file.ts')
    const version = versionOf(readFileSync(join(root, TASK_REL)))
    const bad = await applyOp(root, {
      op: 'addNote',
      id: 'ts-0001-aa',
      version,
      args: { body: '   ' },
    })
    expect(bad.outcome).toBe('refused')

    const ok = await applyOp(root, {
      op: 'addNote',
      id: 'ts-0001-aa',
      version,
      args: { body: 'Unanswered question.' },
    })
    expect(ok.outcome).toBe('ok')
    const written = readFileSync(join(root, TASK_REL), 'utf8')
    expect(written).toContain('## Notes\n\nUnanswered question.\n')
  })
})
