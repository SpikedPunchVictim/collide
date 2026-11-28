// The chip above the Field's board (ts-0203-xn): the latest change of the view that is not undone, from the window's UI
// state, with the ask that made it. It shows nothing until an ask or a client changes the view.
import { useSyncExternalStore } from 'react'
import type { FieldState } from '../field/useField.ts'
import { type UiStore, canUndo } from '../ui/index.ts'
import { AskChip } from './AskChip.tsx'
import { shownChip } from './chip.ts'
import type { AskController } from './controller.ts'
import { type AskState, runOfChip } from './model.ts'

export interface AskChipSlotProps {
  readonly ui: UiStore
  readonly ask: AskState
  readonly controller: AskController
  readonly field: FieldState
}

export function AskChipSlot({ ui, ask, controller, field }: AskChipSlotProps) {
  const state = useSyncExternalStore(ui.subscribe, ui.get, ui.get)
  const chip = shownChip(state)
  if (chip === null) return null
  const count = field.data === null ? null : `${field.data.tasks.length} of ${field.data.corpus.length} tasks`
  return (
    <AskChip
      chip={chip}
      run={runOfChip(ask, chip.id)}
      undo={canUndo(state, chip.id)}
      saved={ask.saved[chip.id] ?? null}
      count={chip.tool === 'set_view' ? count : null}
      base={field.views.find((each) => each.view.name === field.view)}
      views={field.views}
      onUndo={() => ui.dispatch({ type: 'user/undo' })}
      onSave={async (name, view, overwrite) => {
        await field.saveView(view, overwrite)
        controller.savedAs(chip.id, name)
      }}
    />
  )
}
