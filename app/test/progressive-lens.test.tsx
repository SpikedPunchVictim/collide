// Unit tests for progressive streaming lens group rendering (ts-0325-ux).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { LensBoard } from '../src/tasks/LensBoard.tsx'
import { lensBoardOf } from '../src/tasks/lens.ts'
import {
  appendStreamingGroup,
  finishStreamingLens,
  startStreamingLens,
} from '../src/tasks/progressive-lens.ts'
import { loadTasks } from '../src/tasks/load.ts'
import { drawerWorld } from './support/tasks-world.ts'

describe('progressive streaming lens', () => {
  test('renders arriving groups incrementally before final completion', async () => {
    const world = drawerWorld()
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const firstKey = data.tasks[0]!.key

    let stream = startStreamingLens('Group by risk')
    expect(stream.streaming).toBe(true)
    expect(stream.lens.groups).toHaveLength(0)

    // First group arrives mid-stream.
    stream = appendStreamingGroup(stream, {
      name: 'High risk',
      reason: 'Core state changes',
      ids: [firstKey],
    })
    const partialBoard = lensBoardOf(stream.lens, data)
    const midHtml = renderToString(
      <LensBoard
        lens={stream.lens}
        board={partialBoard}
        selectedIds={new Set()}
        selected={null}
        flashed={new Set()}
        onSelect={() => {}}
        onSelectGroup={() => {}}
        streaming={stream.streaming}
      />,
    )
    expect(midHtml).toContain('High risk')
    expect(midHtml).toContain('Streaming groups…')

    // Second group arrives, then stream finishes.
    stream = appendStreamingGroup(stream, {
      name: 'Low risk',
      reason: 'Docs only',
      ids: [],
    })
    stream = finishStreamingLens(stream)
    const finalBoard = lensBoardOf(stream.lens, data)
    const finalHtml = renderToString(
      <LensBoard
        lens={stream.lens}
        board={finalBoard}
        selectedIds={new Set()}
        selected={null}
        flashed={new Set()}
        onSelect={() => {}}
        onSelectGroup={() => {}}
        streaming={stream.streaming}
      />,
    )
    expect(finalHtml).toContain('High risk')
    expect(finalHtml).toContain('Low risk')
    expect(finalHtml).not.toContain('Streaming groups…')
  })
})
