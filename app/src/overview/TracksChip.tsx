// The chip above the Overview's Tracks and Queue rows (ts-0429-af; 0.11, Chips): shows the latest agent change to
// Tracks or Queue that is not undone or dismissed, with Undo, Dismiss/Keep, Close the lens, and Clear the marks. Also
// keeps clear/close controls visible when a lens or highlight remains active after its chip was dismissed or replaced.
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { byWords, chipWord, shownTracksChip, timeWords } from '../ask/chip.ts'
import { type UiState, type UiStore, canUndo } from '../ui/index.ts'

export interface TracksChipProps {
  readonly ui: UiStore
  readonly state: UiState
}

export function TracksChip({ ui, state }: TracksChipProps) {
  const chip = shownTracksChip(state)
  const hasLens = state.screen.lens.tracks !== null
  const hasRunMarks = state.screen.highlight.tracks !== null
  const hasQueueMarks = state.screen.highlight.queue !== null

  const showSecondaryLens = hasLens && chip?.tool !== 'show_groups'
  const showSecondaryRunMarks = hasRunMarks && !(chip?.tool === 'highlight' && chip.surface === 'tracks')
  const showSecondaryQueueMarks = hasQueueMarks && !(chip?.tool === 'highlight' && chip.surface === 'queue')

  if (chip === null && !showSecondaryLens && !showSecondaryRunMarks && !showSecondaryQueueMarks) {
    return null
  }

  const undoable = chip !== null && canUndo(state, chip.id)
  const closeChipLens = () => {
    ui.dispatch({ type: 'user/lens_cleared', surface: 'tracks' })
    ui.dispatch({ type: 'user/chip_dismissed' })
  }
  const clearChipMarks = () => {
    ui.dispatch({ type: 'user/highlight_cleared', surface: chip?.surface === 'queue' ? 'queue' : 'tracks' })
    ui.dispatch({ type: 'user/chip_dismissed' })
  }

  return (
    <section
      aria-label="What the agent changed on Tracks"
      className="flex flex-col gap-1.5 rounded-lg border bg-card px-3 py-2.5"
    >
      <div className="flex flex-wrap items-start gap-2">
        {chip === null ? (
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2 text-xs text-muted-foreground">
            <span>Active agent overlays on Tracks</span>
          </div>
        ) : (
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
            <Badge variant="outline" className="border-primary/40 text-primary">
              {chipWord(chip)}
            </Badge>
            <b className="text-sm">{chip.statement}</b>
          </div>
        )}
        <div className="flex shrink-0 flex-wrap items-center justify-end gap-2">
          {chip === null ? null : undoable ? (
            <Button variant="outline" size="sm" onClick={() => ui.dispatch({ type: 'user/undo' })}>
              Undo
            </Button>
          ) : (
            <span className="text-xs text-muted-foreground">Undo ended: you changed the view</span>
          )}
          {chip?.tool === 'set_view' ? (
            <Button size="sm" onClick={() => ui.dispatch({ type: 'user/chip_dismissed' })}>
              Keep the view
            </Button>
          ) : null}
          {chip?.tool === 'show_groups' ? (
            <>
              <Button variant="outline" size="sm" onClick={closeChipLens}>
                Close the lens
              </Button>
              <Button variant="ghost" size="sm" onClick={() => ui.dispatch({ type: 'user/chip_dismissed' })}>
                Dismiss
              </Button>
            </>
          ) : null}
          {chip?.tool === 'highlight' ? (
            <>
              <Button variant="outline" size="sm" onClick={clearChipMarks}>
                Clear the marks
              </Button>
              <Button variant="ghost" size="sm" onClick={() => ui.dispatch({ type: 'user/chip_dismissed' })}>
                Dismiss
              </Button>
            </>
          ) : null}
          {!showSecondaryLens ? null : (
            <Button
              variant="outline"
              size="sm"
              onClick={() => ui.dispatch({ type: 'user/lens_cleared', surface: 'tracks' })}
            >
              Close the lens
            </Button>
          )}
          {!showSecondaryRunMarks ? null : (
            <Button
              variant="outline"
              size="sm"
              onClick={() => ui.dispatch({ type: 'user/highlight_cleared', surface: 'tracks' })}
            >
              Clear run marks
            </Button>
          )}
          {!showSecondaryQueueMarks ? null : (
            <Button
              variant="outline"
              size="sm"
              onClick={() => ui.dispatch({ type: 'user/highlight_cleared', surface: 'queue' })}
            >
              Clear queue marks
            </Button>
          )}
        </div>
      </div>
      {chip === null || chip.title === null ? null : (
        <div className="text-sm">
          <Badge variant="outline" className="border-waiting/40 text-waiting">
            The agent&apos;s words, unverified
          </Badge>{' '}
          <b>{chip.title}</b>
          {chip.reason === null || chip.reason === '' ? null : `. ${chip.reason}`}
        </div>
      )}
      {chip === null ? null : (
        <div className="text-xs text-muted-foreground">
          {`${byWords(chip)} · changed at ${timeWords(chip.at)}`}
        </div>
      )}
    </section>
  )
}
