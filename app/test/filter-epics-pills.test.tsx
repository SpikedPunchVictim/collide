// Unit tests for floating Filters and Epics pills (ts-0494-tf).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { FilterEpicsPills } from '../src/tasks/FilterEpicsPills.tsx'

describe('FilterEpicsPills', () => {
  test('renders Filters and Epics pills with counts when closed', () => {
    const html = renderToString(
      <FilterEpicsPills
        filterCount={2}
        epicCount={1}
        hasEpics
        filtersPanel={<p>filters body</p>}
        epicsPanel={<p>epics body</p>}
      />,
    )
    expect(html).toContain('Filters')
    expect(html).toContain('2')
    expect(html).toContain('Epics')
    expect(html).toContain('1')
    expect(html).not.toContain('filters body')
    expect(html).not.toContain('epics body')
  })

  test('hides Epics pill when the board has no epics', () => {
    const html = renderToString(
      <FilterEpicsPills
        filterCount={0}
        epicCount={0}
        hasEpics={false}
        filtersPanel={<p>filters body</p>}
        epicsPanel={<p>epics body</p>}
      />,
    )
    expect(html).toContain('Filters')
    expect(html).not.toContain('Epics')
  })
})
