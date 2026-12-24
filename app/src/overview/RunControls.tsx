// Pause, carry on and stop for the run picked (ts-0556-pz). Icons only, each with its words for a screen reader and in a
// tooltip. A stop ends the agent for good, so it asks once first.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { Icon } from '../chat/Icon.tsx'
import type { Loop } from '../loop/loop.ts'
import type { RunSummary } from '../loop/types.ts'

const PAUSE = 'M9 5v14M15 5v14'
const CARRY_ON = 'M7 5l12 7-12 7z'
const STOP = 'M7 6h10a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1z'

function IconButton(props: { words: string; path: string; disabled: boolean; onClick: () => void }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button variant="ghost" size="icon-sm" aria-label={props.words} disabled={props.disabled} onClick={props.onClick}>
          <Icon path={props.path} />
        </Button>
      </TooltipTrigger>
      <TooltipContent>{props.words}</TooltipContent>
    </Tooltip>
  )
}

export interface RunControlsProps {
  readonly run: RunSummary
  readonly sending: boolean
  readonly actions: Pick<Loop, 'stopRun' | 'pauseRun' | 'resumeRun'>
}

/** Give it the run's id as its key: what it asks and says is of one run. */
export function RunControls({ run, sending, actions }: RunControlsProps) {
  const [asked, setAsked] = useState(false)
  const [stopping, setStopping] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const held = run.state.state === 'paused' && run.state.cause === 'person'
  const running = run.state.state === 'running'

  const pause = async () => {
    setAsked(true)
    const refused = await actions.pauseRun(run.id)
    setProblem(refused)
    if (refused !== null) setAsked(false)
  }
  const carryOn = async () => {
    setAsked(false)
    setProblem(await actions.resumeRun(run.id))
  }

  if (stopping) {
    return (
      <div role="group" aria-label="Stop this run?" className="flex flex-wrap items-center gap-2 text-sm">
        <span>Stop this run? Its agent cannot carry on.</span>
        <Button variant="outline" size="sm" autoFocus onClick={() => setStopping(false)}>
          Keep the run
        </Button>
        <Button
          variant="destructive"
          size="sm"
          disabled={sending}
          onClick={() => {
            setStopping(false)
            void actions.stopRun(run.id)
          }}
        >
          Stop the run
        </Button>
      </div>
    )
  }
  return (
    <div className="flex flex-wrap items-center gap-2">
      <span role="status" className="text-xs text-muted-foreground">
        {problem ?? (asked && running ? 'Pausing once this step ends' : '')}
      </span>
      {held ? (
        <IconButton words="Carry on" path={CARRY_ON} disabled={sending} onClick={() => void carryOn()} />
      ) : running ? (
        <IconButton words="Pause the run" path={PAUSE} disabled={asked} onClick={() => void pause()} />
      ) : null}
      <IconButton words="Stop the run" path={STOP} disabled={sending} onClick={() => setStopping(true)} />
    </div>
  )
}
