// Reducer tests for the Lines control over two open boards (0.11; revision 22; ts-0417-gj).
import { describe, expect, test } from 'vitest'
import {
  ALL_LINES,
  QUEUE_LINES_KEY,
  SELECTED_LINE,
  TRACKS_LINES_KEY,
  availableLines,
  initialLinesState,
  isLineChecked,
  itemMatchesLines,
  lineTag,
  linesChoiceLabel,
  linesReducer,
  linesSummary,
  loadLinesState,
  parseLinesChoice,
  resolveItemLine,
  runMatchesLines,
  saveLinesChoice,
  serializeLinesChoice,
} from '../src/overview/lines.ts'
import type { BoardSummary } from '../src/loop/types.ts'
import { memoryStore } from '../src/tasks/folds.ts'
import { board, missingBoard, permissionItem, run } from './support/loop-world.ts'

const multiBoard = (id: string, root: string, refs: readonly string[]): BoardSummary => ({
  id,
  root,
  lines: refs.map((ref_name) => ({ ref_name, root, trust: { state: 'trusted' as const, hash: 'h' } })),
})

const alpha = multiBoard('b-alpha', '/work/alpha', ['main', 'feature/x'])
const beta = multiBoard('b-beta', '/work/beta', ['main'])
const twoBoards = [alpha, beta]

const rAlphaMain = run('r-a1', 'plan:a1', { board: 'b-alpha', line: 'main', started_ms: 1_000 })
const rAlphaFeat = run('r-a2', 'plan:a2', { board: 'b-alpha', line: 'feature/x', started_ms: 2_000 })
const rBetaMain = run('r-b1', 'plan:b1', { board: 'b-beta', line: 'main', started_ms: 3_000 })
const allRuns = [rAlphaMain, rAlphaFeat, rBetaMain]

const qAlphaMain = { ...permissionItem('q-a1', 'r-a1', 'plan:a1'), since_ms: 100 }
const qBetaMain = { ...permissionItem('q-b1', 'r-b1', 'plan:b1'), since_ms: 200 }
const allItems = [qAlphaMain, qBetaMain]

describe('initial state and defaults', () => {
  test('both Tracks and Queue start on all lines so no decision on another line is missed', () => {
    const state = initialLinesState()
    expect(state.tracks).toEqual(ALL_LINES)
    expect(state.queue).toEqual(ALL_LINES)
    expect(state.revealed).toEqual([])
    expect(state.showHidden).toBe(false)
    const summary = linesSummary(state, twoBoards, allRuns, allItems, 'b-alpha')
    expect(summary.totalWaiting).toBe(2)
    expect(summary.visibleRuns.map((r) => r.id)).toEqual(['r-a1', 'r-a2', 'r-b1'])
    expect(summary.hiddenItems).toEqual([])
  })

  test('Tracks and Queue remember their own independent choices', () => {
    let state = initialLinesState()
    state = linesReducer(state, { type: 'set_choice', surface: 'tracks', choice: SELECTED_LINE })
    expect(state.tracks).toEqual(SELECTED_LINE)
    expect(state.queue).toEqual(ALL_LINES)

    state = linesReducer(state, {
      type: 'set_choice',
      surface: 'queue',
      choice: { mode: 'picked', lines: [{ board: 'b-beta', line: 'main' }] },
    })
    expect(state.tracks).toEqual(SELECTED_LINE)
    expect(state.queue).toEqual({ mode: 'picked', lines: [{ board: 'b-beta', line: 'main' }] })
  })
})

describe('filtering over two boards', () => {
  test('selected line filters to the active board default line while keeping total waiting count', () => {
    const state = linesReducer(initialLinesState(), { type: 'set_both', choice: SELECTED_LINE })
    const summary = linesSummary(state, twoBoards, allRuns, allItems, 'b-alpha')
    expect(summary.selected).toEqual({ board: 'b-alpha', line: 'main' })
    expect(summary.visibleRuns.map((r) => r.id)).toEqual(['r-a1'])
    expect(summary.totalWaiting).toBe(2)
    expect(summary.hiddenItems.map((i) => i.id)).toEqual(['q-b1'])
    expect(summary.nextHiddenItem?.id).toBe('q-b1')
  })

  test('Tracks on one line still counts an item on the other board in the badge and hidden-items link', () => {
    let state = linesReducer(initialLinesState(), { type: 'set_both', choice: SELECTED_LINE })
    const before = linesSummary(state, twoBoards, allRuns, allItems, 'b-alpha')
    expect(before.totalWaiting).toBe(2)
    expect(before.hiddenItems.map((i) => i.id)).toEqual(['q-b1'])
    expect(lineTag(resolveItemLine(qBetaMain, allRuns, twoBoards))).toBe('beta · main')

    // Revealing (`o`) shows the item without changing the control or either choice.
    state = linesReducer(state, { type: 'reveal_item', id: 'q-b1' })
    expect(state.tracks).toEqual(SELECTED_LINE)
    expect(state.queue).toEqual(SELECTED_LINE)
    expect(state.revealed).toEqual(['q-b1'])

    const after = linesSummary(state, twoBoards, allRuns, allItems, 'b-alpha')
    expect(after.totalWaiting).toBe(2)
    expect(after.hiddenItems.map((i) => i.id)).toEqual(['q-b1'])
    expect(after.visibleRuns.map((r) => r.id)).toEqual(['r-a1'])

    // Answering the item removes it from revealed cleanly.
    state = linesReducer(state, { type: 'clear_revealed', items: [qAlphaMain] })
    expect(state.revealed).toEqual([])
  })

  test('toggling a line from all mode creates a hand-picked set without that line', () => {
    let state = initialLinesState()
    state = linesReducer(state, {
      type: 'toggle_both_line',
      target: { board: 'b-beta', line: 'main' },
      boards: twoBoards,
      boardId: 'b-alpha',
    })
    expect(state.tracks).toEqual({
      mode: 'picked',
      lines: [
        { board: 'b-alpha', line: 'main' },
        { board: 'b-alpha', line: 'feature/x' },
      ],
    })
    expect(isLineChecked({ board: 'b-alpha', line: 'main' }, state.tracks, { board: 'b-alpha', line: 'main' })).toBe(true)
    expect(isLineChecked({ board: 'b-beta', line: 'main' }, state.tracks, { board: 'b-alpha', line: 'main' })).toBe(false)
  })

  test('toggling a line from selected mode adds it to a hand-picked set', () => {
    let state = linesReducer(initialLinesState(), { type: 'set_choice', surface: 'tracks', choice: SELECTED_LINE })
    state = linesReducer(state, {
      type: 'toggle_line',
      surface: 'tracks',
      target: { board: 'b-beta', line: 'main' },
      boards: twoBoards,
      boardId: 'b-alpha',
    })
    expect(state.tracks).toEqual({
      mode: 'picked',
      lines: [
        { board: 'b-alpha', line: 'main' },
        { board: 'b-beta', line: 'main' },
      ],
    })
    expect(linesChoiceLabel(state.tracks, { board: 'b-alpha', line: 'main' }, twoBoards)).toBe('2 lines')
  })

  test('a line added later joins "all lines", not a hand-picked set', () => {
    const withNewLine = [alpha, multiBoard('b-beta', '/work/beta', ['main', 'release'])]
    const rBetaRelease = run('r-b2', 'plan:b2', { board: 'b-beta', line: 'release', started_ms: 4_000 })

    expect(runMatchesLines(rBetaRelease, ALL_LINES, { board: 'b-alpha', line: 'main' })).toBe(true)

    const picked = {
      mode: 'picked' as const,
      lines: [
        { board: 'b-alpha', line: 'main' },
        { board: 'b-beta', line: 'main' },
      ],
    }
    expect(runMatchesLines(rBetaRelease, picked, { board: 'b-alpha', line: 'main' })).toBe(false)
    expect(availableLines(withNewLine)).toHaveLength(4)
  })

  test('a missing board or removed line leaves hand-picked sets on sync', () => {
    let state = linesReducer(initialLinesState(), {
      type: 'set_both',
      choice: {
        mode: 'picked',
        lines: [
          { board: 'b-alpha', line: 'main' },
          { board: 'b-alpha', line: 'feature/x' },
          { board: 'b-beta', line: 'main' },
        ],
      },
    })
    const updatedBoards = [board('b-alpha', '/work/alpha', 'main'), missingBoard('b-beta', '/work/beta')]
    state = linesReducer(state, { type: 'sync_boards', boards: updatedBoards })
    expect(state.tracks).toEqual({ mode: 'picked', lines: [{ board: 'b-alpha', line: 'main' }] })
    expect(state.queue).toEqual({ mode: 'picked', lines: [{ board: 'b-alpha', line: 'main' }] })
  })

  test('board-level source_check item matches when any line of its board is shown', () => {
    const sourceCheck = {
      ...permissionItem('source-check:b-alpha:github', '', ''),
      run: undefined,
      kind: 'source_check' as const,
      source: 'github',
    }
    const pickedAlphaFeat = { mode: 'picked' as const, lines: [{ board: 'b-alpha', line: 'feature/x' }] }
    const pickedBeta = { mode: 'picked' as const, lines: [{ board: 'b-beta', line: 'main' }] }
    expect(itemMatchesLines(sourceCheck, allRuns, twoBoards, pickedAlphaFeat, null)).toBe(true)
    expect(itemMatchesLines(sourceCheck, allRuns, twoBoards, pickedBeta, null)).toBe(false)
    expect(itemMatchesLines(sourceCheck, allRuns, twoBoards, SELECTED_LINE, { board: 'b-alpha', line: 'main' })).toBe(
      true,
    )
    expect(itemMatchesLines(sourceCheck, allRuns, twoBoards, SELECTED_LINE, { board: 'b-beta', line: 'main' })).toBe(
      false,
    )
  })

  test('board-level questions_keep item resolves to its board and matches line filters', () => {
    const questionsKeep = {
      ...permissionItem('questions-keep:b-alpha:plain', '', ''),
      run: undefined,
      kind: 'questions_keep' as const,
      source: 'plain',
      tokens: ['notes', 'items', 'local', 'none'],
      answers: ['text' as const],
    }
    expect(resolveItemLine(questionsKeep, allRuns, twoBoards)).toEqual({
      board: 'b-alpha',
      boardName: 'alpha',
      line: 'main',
    })
    const pickedAlphaFeat = { mode: 'picked' as const, lines: [{ board: 'b-alpha', line: 'feature/x' }] }
    const pickedBeta = { mode: 'picked' as const, lines: [{ board: 'b-beta', line: 'main' }] }
    expect(itemMatchesLines(questionsKeep, allRuns, twoBoards, pickedAlphaFeat, null)).toBe(true)
    expect(itemMatchesLines(questionsKeep, allRuns, twoBoards, pickedBeta, null)).toBe(false)
    expect(itemMatchesLines(questionsKeep, allRuns, twoBoards, SELECTED_LINE, { board: 'b-alpha', line: 'main' })).toBe(
      true,
    )
    expect(itemMatchesLines(questionsKeep, allRuns, twoBoards, SELECTED_LINE, { board: 'b-beta', line: 'main' })).toBe(
      false,
    )
  })
})

describe('persistence', () => {
  test('saves and loads tracks and queue choices separately and rejects corrupt data', () => {
    const store = memoryStore()
    const pickedTracks = { mode: 'picked' as const, lines: [{ board: 'b-alpha', line: 'feature/x' }] }
    saveLinesChoice(store, 'tracks', pickedTracks)
    saveLinesChoice(store, 'queue', SELECTED_LINE)

    const loaded = loadLinesState(store)
    expect(loaded.tracks).toEqual(pickedTracks)
    expect(loaded.queue).toEqual(SELECTED_LINE)

    store.setItem(TRACKS_LINES_KEY, '{bad json')
    store.setItem(QUEUE_LINES_KEY, serializeLinesChoice({ mode: 'picked', lines: [{ board: 'b-beta', line: 'main' }] }))
    const recovered = loadLinesState(store)
    expect(recovered.tracks).toEqual(ALL_LINES)
    expect(recovered.queue).toEqual({ mode: 'picked', lines: [{ board: 'b-beta', line: 'main' }] })
    expect(parseLinesChoice('{"mode":"unknown"}')).toEqual(ALL_LINES)
  })
})
