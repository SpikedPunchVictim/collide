import { describe, expect, test } from 'vitest'
import { trustedOf, untrustWhy } from '../src/field/trust.ts'
import { task } from './support/field-world.ts'

// The words that say a task is untrusted, for each author association (ts-0301-qy; 0.9; note 109 of the board mock).
// Core's rule is `trust_of`: OWNER, MEMBER and COLLABORATOR, in capitals, are trusted, and nothing else is.

const FENCED = 'Its text reaches an agent only fenced as untrusted, and a run on it asks before every command.'
const ISSUE = 'github:acme/shop#7'
const DRAFT = 'github:acme/projects/3/draft/7f2a'

/** An issue by `author`, with the association GitHub gave, or none. */
const issue = (association?: string | null, author = 'someone-real') =>
  task(ISSUE, 'An issue', 'open', 'ready', {
    kind: 'issue',
    provenance: { author, ...(association === undefined ? {} : { association }) },
  })

describe('the words of an untrusted task', () => {
  test.each(['OWNER', 'MEMBER', 'COLLABORATOR'])('say nothing of an issue by a %s', (association) => {
    expect(untrustWhy(issue(association))).toBeNull()
  })

  test.each([
    'CONTRIBUTOR',
    'FIRST_TIME_CONTRIBUTOR',
    'FIRST_TIMER',
    'MANNEQUIN',
    'NONE',
    'collaborator',
    'Owner',
    '',
    'SOMETHING_NEW',
  ])('say why for an issue by %j', (association) => {
    expect(untrustWhy(issue(association))).toBe(`Opened by someone outside acme/shop. ${FENCED}`)
  })

  test('say why for an issue with no association, or a null one', () => {
    const words = `Opened by someone outside acme/shop. ${FENCED}`
    expect(untrustWhy(issue())).toBe(words)
    expect(untrustWhy(issue(null))).toBe(words)
  })

  test('say that a draft item has no author on record', () => {
    const draft = task(DRAFT, 'A draft', 'Todo', 'backlog', { kind: 'draft' })
    expect(untrustWhy(draft)).toBe(`A draft item in a project has no author on record. ${FENCED}`)
  })

  test('are the draft words even when a draft names its creator, and the creator is not in them', () => {
    const draft = task(DRAFT, 'A draft', 'Todo', 'backlog', { kind: 'draft', provenance: { author: 'drafter-dana' } })
    expect(untrustWhy(draft)).toBe(`A draft item in a project has no author on record. ${FENCED}`)
  })

  test('never name the author', () => {
    expect(untrustWhy(issue('CONTRIBUTOR', 'outsider-sam'))).not.toContain('outsider-sam')
  })

  test('name no repo for an issue whose key does not say one', () => {
    const other = task('tracker:77', 'A ticket', 'open', 'ready', { provenance: { author: 'x', association: 'NONE' } })
    expect(untrustWhy(other)).toBe(`Opened by someone outside this repo. ${FENCED}`)
  })

  test('say nothing of a task that reports no provenance, such as a plan task', () => {
    expect(untrustWhy(task('plan:ts-0001-aa', 'A plan task', 'ready', 'ready'))).toBeNull()
  })

  test('agree with the query rule: untrusted exactly when trustedOf is false', () => {
    for (const association of ['OWNER', 'MEMBER', 'COLLABORATOR', 'CONTRIBUTOR', 'NONE', undefined, null]) {
      const each = issue(association)
      expect(untrustWhy(each) === null).toBe(trustedOf(each))
    }
  })
})
