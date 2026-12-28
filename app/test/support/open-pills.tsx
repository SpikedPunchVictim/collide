// The Filters and Epics pills with both panels drawn open. A render to text cannot click a pill, so a test of the
// Tasks page mocks `FilterEpicsPills.tsx` with this to see what the page puts behind them.
import type { FilterEpicsPillsProps } from '../../src/tasks/FilterEpicsPills.tsx'

export function FilterEpicsPills({ hasEpics, filtersPanel, epicsPanel }: FilterEpicsPillsProps) {
  return (
    <>
      {filtersPanel}
      {hasEpics ? epicsPanel : null}
    </>
  )
}
