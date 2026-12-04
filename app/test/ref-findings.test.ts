import { describe, expect, test } from 'vitest'
import { piecesText, refFindingPieces } from '../src/loop/ref-findings.ts'
import type { RefFinding } from '../src/loop/types.ts'

// The sentence of each finding on a review card (ts-0263-rd; mock note 77). The ids are cut to 7 characters, the name
// loses its `refs/heads/` or `refs/tags/`, and the name is a piece of code, never markup.

const FULL_A = '3f2a91c0d4e5b6a7988776655443322110ffeedd'
const FULL_B = '8d04e7b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7'
const words = (finding: RefFinding) => piecesText(refFindingPieces(finding))

describe('a finding in words', () => {
  test('a branch that moved says where it was and where it is, with 7-character ids', () => {
    const finding: RefFinding = {
      change: 'moved',
      name: 'refs/heads/main',
      before: FULL_A,
      after: FULL_B,
      checked_out: true,
    }
    expect(words(finding)).toBe(
      'Branch `main` moved while this run worked, and Collide did not move it. ' +
        'It was at `3f2a91c` at launch and is at `8d04e7b` now. ' +
        'If you did not move it either, the run did. Check before you accept.',
    )
  })

  test('a tag that moved says Tag and drops refs/tags/', () => {
    const finding: RefFinding = {
      change: 'moved',
      name: 'refs/tags/v1',
      before: FULL_A,
      after: FULL_B,
      checked_out: false,
    }
    expect(words(finding)).toMatch(/^Tag `v1` moved while this run worked, and Collide did not move it\. /)
  })

  test('a branch that was made says so, and does not say where it was', () => {
    const finding: RefFinding = { change: 'created', name: 'refs/heads/x', after: FULL_B, checked_out: false }
    expect(words(finding)).toBe(
      'Branch `x` was made while this run worked, and Collide did not make it. ' +
        'If you did not make it either, the run did. Check before you accept.',
    )
  })

  test('a tag that was made says Tag', () => {
    const finding: RefFinding = { change: 'created', name: 'refs/tags/v2', after: FULL_B, checked_out: false }
    expect(words(finding)).toMatch(/^Tag `v2` was made while this run worked/)
  })

  test('a branch that was deleted says so', () => {
    const finding: RefFinding = { change: 'deleted', name: 'refs/heads/x', before: FULL_A, checked_out: false }
    expect(words(finding)).toBe(
      'Branch `x` was deleted while this run worked, and Collide did not delete it. ' +
        'If you did not delete it either, the run did. Check before you accept.',
    )
  })

  test('a count of more changes says how many', () => {
    expect(words({ change: 'more', count: 4 })).toBe('4 more branches and tags changed.')
  })

  test('one more change does not say branches', () => {
    expect(words({ change: 'more', count: 1 })).toBe('1 more branch or tag changed.')
  })

  test('a comparison that could not be made gives the record\'s reason', () => {
    expect(words({ change: 'not_checked', reason: 'git for-each-ref failed' })).toBe(
      'Collide could not check the other branches and tags: git for-each-ref failed.',
    )
  })

  test('the name is a piece of code, kept as written with markup in it', () => {
    const name = 'refs/heads/<b>x</b>&"`'
    const finding: RefFinding = { change: 'created', name, after: FULL_B, checked_out: false }
    const code = refFindingPieces(finding).filter((piece) => piece.code === true)
    expect(code.map((piece) => piece.text)).toEqual(['<b>x</b>&"`'])
  })

  test('an id shorter than 7 characters is kept whole', () => {
    const finding: RefFinding = {
      change: 'moved',
      name: 'refs/heads/m',
      before: 'abc',
      after: 'abcdefgh',
      checked_out: false,
    }
    expect(words(finding)).toContain('It was at `abc` at launch and is at `abcdefg` now.')
  })
})
