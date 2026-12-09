// The chip above the Field's board (ts-0203-xn): the latest change of the view that is not undone, from the window's UI
// state, with the ask that made it. It shows nothing until an ask or a client changes the view.
import { useSyncExternalStore } from 'react'
import type { FieldState } from '../field/useField.ts'
import type { SnapshotsState } from '../field/useSnapshots.ts'
import { countOf, countWords } from '../lib/format.ts'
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
  readonly snapshots: SnapshotsState
}

export function AskChipSlot({ ui, ask, controller, field, snapshots }: AskChipSlotProps) {
  const state = useSyncExternalStore(ui.subscribe, ui.get, ui.get)
  const chip = shownChip(state)
  if (chip === null) return null
  const { data } = field
  const count = data === null ? null : `${countWords(data.tasks.length)} of ${countOf(data.corpus.length, 'task')}`
  return (
    <AskChip
      chip={chip}
      run={runOfChip(ask, chip.id)}
      undo={canUndo(state, chip.id)}
      saved={ask.saved[chip.id] ?? null}
      count={chip.tool === 'set_view' ? count : null}
      base={field.views.find((each) => each.view.name === field.view)}
      views={field.views}
      snapshots={snapshots.entries.map((entry) => entry.name)}
      onUndo={() => ui.dispatch({ type: 'user/undo' })}
      onSave={async (name, view, overwrite) => {
        // The screen stays as the change made it, so Undo stays, as after Save snapshot.
        await field.saveView(view, overwrite, { select: false })
        controller.savedAs(chip.id, name)
      }}
      onSaveSnapshot={async (name, overwrite) => {
        if (chip.lens === undefined) throw new Error('This change made no lens to keep.')
        await snapshots.save(chip.lens, name, overwrite)
        controller.savedAs(chip.id, name)
      }}
      onKeep={() => ui.dispatch({ type: 'user/chip_dismissed' })}
      onClose={() => {
        // Close the lens and Clear the marks take what the chip put on the screen off, and the chip goes with it.
        if (chip.tool === 'show_groups') ui.dispatch({ type: 'user/lens_cleared', surface: 'field' })
        if (chip.tool === 'highlight') ui.dispatch({ type: 'user/highlight_cleared', surface: 'field' })
        ui.dispatch({ type: 'user/chip_dismissed' })
      }}
    />
  )
}
