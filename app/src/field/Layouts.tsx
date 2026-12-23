// The Field's other two layouts (ts-0187-hb; 0.11, Field; note 11 of the board mock): the run order, as numbered steps
// of cards, and the graph, as the same steps in columns with a line from each blocker to what it holds up. Both draw
// what the daemon walked (`walk.ts`), under a goal bar that says what the walk is toward. The graph's lines are svg
// attributes and classes, and a task's place is a React `style` prop, so none of it is a `<style>` or a style string
// (the content security policy, `style-src 'self'`).
import { ListState } from '../components/list-state.tsx'
import { Callout } from '@/components/callout'
import { useEffect, useMemo, useRef, useState } from 'react'
import { NativeSelect } from '@/components/ui/native-select'
import { LIFT, cn } from '@/lib/utils'
import { CardButton } from './CardButton.tsx'
import { DOT } from './colours.ts'
import { LAYOUTS, type LayoutKind } from './layout.ts'
import { cardIdOf, cardOf, shortIdOf } from './model.ts'
import type { FieldData, Task } from './types.ts'
import { GEOMETRY, type Goal, chainOf, edgeId, graphOf, walkWords } from './walk.ts'

/** The switch between the layouts. The one shown is pressed. */
export function LayoutSwitch({ layout, onChoose }: { layout: LayoutKind; onChoose: (layout: LayoutKind) => void }) {
  return (
    <div role="group" aria-label="Layout" className="ml-auto inline-flex overflow-hidden rounded-md border">
      {LAYOUTS.map((each) => (
        <button
          key={each.id}
          type="button"
          aria-pressed={each.id === layout}
          onClick={() => onChoose(each.id)}
          className={cn(
            'cursor-pointer bg-card px-2.5 py-1 text-sm not-first:border-l',
            'focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring',
            each.id === layout && 'bg-primary/10 font-semibold text-primary',
          )}
        >
          {each.word}
        </button>
      ))}
    </div>
  )
}

interface GoalBarProps {
  /** The title of the goal a view has of its own, which is not for the person to change. Null when there is none. */
  readonly own: string | null
  readonly goals: readonly Goal[]
  readonly goal: string | null
  readonly onGoal: (goal: string) => void
  /** What the walk is, in words: how many tasks in how many steps, and what is walked. */
  readonly words: string
}

function GoalBar({ own, goals, goal, onGoal, words }: GoalBarProps) {
  return (
    <div role="group" aria-label="Goal" className="flex flex-wrap items-center gap-3">
      {own !== null ? (
        <>
          <span className="font-semibold">Toward</span>
          <b>{own}</b>
        </>
      ) : (
        <>
          <label htmlFor="goal" className="font-semibold">
            Toward
          </label>
          <NativeSelect
            id="goal"
            className="w-auto min-w-48"
            value={goal ?? goals[0]?.id ?? ''}
            onChange={(event) => onGoal(event.target.value)}
          >
            {goals.map((each) => (
              <option key={each.id} value={each.id}>
                {each.title}
              </option>
            ))}
          </NativeSelect>
        </>
      )}
      <span className="text-muted-foreground">{words}</span>
    </div>
  )
}

export interface WalkViewProps {
  readonly layout: 'run-order' | 'graph'
  readonly data: FieldData
  /** The tasks of each step, which the daemon walked toward the goal. */
  readonly steps: readonly (readonly Task[])[]
  /** The keys of the tasks that wait on each other, which the walk could not put in order. */
  readonly cycle: readonly string[]
  /** The title of the view's own goal, or null for a view that has none and is walked toward a pick. */
  readonly own: string | null
  readonly goals: readonly Goal[]
  readonly goal: string | null
  readonly onGoal: (goal: string) => void
  /** Why the daemon refused the walk, or null. */
  readonly problem: string | null
  /** Whether the walk has been read yet. */
  readonly read: boolean
  readonly selected: string | null
  /** The ids of the cards of the picked epic, which are lit. */
  readonly lit: ReadonlySet<string>
  readonly onSelect: (id: string) => void
}

const RUN_WORDS = 'Only open tasks are walked; finished ones are left out.'
const GRAPH_WORDS = 'A line runs from each blocker to what it holds up. Hover a task to light its chain.'

/** The empty run order's words (ts-0311-nv; note 106): what is missing, and when it fills. */
const NOTHING_OPEN = 'Nothing open to put in order.'
const NOTHING_OPEN_HINT = 'A task shows here when it is open and the goal needs it.'

/** The run order or the graph, under its goal bar, or the words for why there is none. */
export function WalkView(props: WalkViewProps) {
  const { layout, data, steps, own, goals, problem, read } = props
  if (own === null && goals.length === 0) {
    return <ListState kind="empty" title={NOTHING_OPEN} hint={NOTHING_OPEN_HINT} />
  }
  const words = `${walkWords(steps)} ${layout === 'graph' ? GRAPH_WORDS : RUN_WORDS}`
  const bar = <GoalBar own={own} goals={goals} goal={props.goal} onGoal={props.onGoal} words={read ? words : ''} />
  if (problem !== null) {
    return (
      <div className="flex min-w-0 flex-1 flex-col gap-3">
        {bar}
        <ListState kind="error" title="The tasks could not be put in order." reason={problem} />
      </div>
    )
  }
  if (!read) {
    return (
      <div className="flex min-w-0 flex-1 flex-col gap-3">
        {bar}
        <ListState kind="loading" label="Putting the tasks in order" />
      </div>
    )
  }
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-3">
      {bar}
      {steps.length === 0 ? (
        <ListState kind="empty" title={NOTHING_OPEN} hint={NOTHING_OPEN_HINT} />
      ) : layout === 'graph' ? (
        <Graph {...props} />
      ) : (
        <RunOrder {...props} />
      )}
    </div>
  )
}

/** The fade between lit, dimmed and plain (ts-0495-gm). Reduced motion turns it off with every other transition. */
const FADE = 'duration-(--dur-normal) ease-(--ease-in-out)'

/** A line, and a line that is lit or dimmed: the colour and width are classes, so no style string is made. */
const LINE = cn(
  'fill-none stroke-input stroke-[1.6] transition-[opacity,stroke,stroke-width]',
  FADE,
  'data-[hot=true]:stroke-primary data-[hot=true]:stroke-[2.4] data-[dim=true]:opacity-35 data-away:transition-none',
)

/** The soft light around a lit line: a wide faint stroke, on a layer of its own that swells and eases. */
const GLOW = cn('fill-none stroke-primary stroke-[8] opacity-0 transition-opacity', FADE)

/** A task of the graph, which sits where `style` puts it. */
const NODE = cn(
  'absolute flex cursor-pointer flex-col justify-center gap-0.5 rounded-lg border bg-card px-2.5 text-left',
  LIFT,
  'transition-[opacity,border-color,box-shadow]',
  'data-[dim=true]:opacity-40 data-[near=true]:border-primary data-away:transition-none',
  'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
)

/** How long the light stays after the pointer or the focus is off every task, so it can cross to the next. */
const LINGER_MS = 200

/**
 * Marks the tasks and lines that are out of sight, which then change with no fade. A fade starting on each of 500 tasks
 * at once makes a long frame (ts-0495-gm), and nobody sees the ones out of sight.
 */
function useFadeInSight(graph: ReturnType<typeof graphOf>) {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (ref.current === null) return
    const seen = new IntersectionObserver(
      (entries) => entries.forEach((each) => each.target.toggleAttribute('data-away', !each.isIntersecting)),
      { rootMargin: '100px' },
    )
    ref.current.querySelectorAll('button, path[data-from]').forEach((each) => seen.observe(each))
    return () => seen.disconnect()
  }, [graph])
  return ref
}

/** How clear a lit task or line is: itself and its direct neighbours fully, each step further a little fainter. */
const strength = (steps: number) => Math.max(0.6, 1 - Math.max(0, steps - 1) * 0.12)

/** The task whose chain is lit, and what changes it. */
function useLitTask() {
  const [lit, setLit] = useState<string | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const set = (key: string | null) => {
    clearTimeout(timer.current)
    setLit(key)
  }
  const clearSoon = () => {
    clearTimeout(timer.current)
    timer.current = setTimeout(() => setLit(null), LINGER_MS)
  }
  useEffect(() => () => clearTimeout(timer.current), [])
  return { lit, light: set, clear: () => set(null), clearSoon }
}

const startWords = (index: number) => (index === 0 ? 'can start now' : `after step ${index}`)

function RunOrder({ data, steps, selected, lit, onSelect }: WalkViewProps) {
  return (
    <ol aria-label="Run order" className="flex flex-col gap-2.5">
      {steps.map((step, index) => (
        <li key={index} className="grid grid-cols-[150px_1fr] items-start gap-3">
          <div className="pt-2">
            <b className="block">{`Step ${index + 1}`}</b>
            <span className="text-sm text-muted-foreground">{startWords(index)}</span>
          </div>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-2">
            {step.map((task) => {
              const card = cardOf(task, data, 'category')
              const on = card.id === selected
              return (
                <CardButton
                  key={card.id}
                  card={card}
                  selected={on}
                  flash={false}
                  lit={lit.has(card.id)}
                  onSelect={onSelect}
                />
              )
            })}
          </div>
        </li>
      ))}
    </ol>
  )
}

function Graph({ data, steps, cycle, selected, lit: picked, onSelect }: WalkViewProps) {
  const graph = useMemo(() => graphOf(steps, cycle), [steps, cycle])
  // The task that has the pointer or the focus: its chain is lit and the rest is dimmed.
  const { lit, light, clear, clearSoon } = useLitTask()
  const { hot, near } = useMemo(() => chainOf(graph, lit), [graph, lit])
  const lighting = near.size > 0
  const inSight = useFadeInSight(graph)
  const { left, W, nw, nh } = GEOMETRY
  const knotted = steps.flat().filter((task) => cycle.includes(task.key))
  const names = knotted.map((task) => task.title).join(', ')
  return (
    <>
      {knotted.length === 0 ? null : (
        <Callout tone="warning" role="status" aria-label="A cycle" className="px-3.5 py-2.5">
          {`These tasks wait on each other, so no line is drawn among them: ${names}.`}
        </Callout>
      )}
      <div aria-label="Graph" className="overflow-x-auto rounded-lg border bg-muted" onMouseLeave={clear}>
        <div ref={inSight} className="relative" style={{ width: graph.width, height: graph.height }}>
          <svg
            width={graph.width}
            height={graph.height}
            aria-hidden="true"
            data-glow
            className="pointer-events-none absolute inset-0 animate-[graph-glow_4s_ease-in-out_infinite_alternate] motion-reduce:animate-none"
          >
            {graph.edges.map((edge) => {
              const steps = hot.get(edgeId(edge))
              return (
                <path
                  key={edgeId(edge)}
                  d={edge.d}
                  className={GLOW}
                  style={steps === undefined ? undefined : { opacity: 0.25 * strength(steps) }}
                />
              )
            })}
          </svg>
          <svg
            width={graph.width}
            height={graph.height}
            aria-hidden="true"
            className="pointer-events-none absolute inset-0"
          >
            {graph.edges.map((edge) => {
              const steps = hot.get(edgeId(edge))
              return (
                <path
                  key={edgeId(edge)}
                  data-from={edge.from}
                  data-to={edge.to}
                  data-hot={steps === undefined ? undefined : 'true'}
                  data-dim={lighting && steps === undefined ? 'true' : undefined}
                  style={steps === undefined ? undefined : { opacity: strength(steps) }}
                  d={edge.d}
                  className={LINE}
                />
              )
            })}
          </svg>
          {steps.map((_, index) => (
            <span
              key={index}
              className="absolute top-2 text-xs font-semibold text-muted-foreground"
              style={{ left: left + index * W }}
            >
              {index === 0 ? 'Step 1 · can start now' : `Step ${index + 1}`}
            </span>
          ))}
          {graph.nodes.map((node) => {
            const id = cardIdOf(node.task)
            const distance = near.get(node.task.key)
            return (
              <button
                key={id}
                type="button"
                data-card={id}
                data-dim={lighting && distance === undefined ? 'true' : undefined}
                data-near={distance !== undefined && distance <= 1 ? 'true' : undefined}
                data-lit={picked.has(id) ? 'true' : undefined}
                aria-current={id === selected}
                title={node.task.title}
                onClick={() => onSelect(id)}
                onMouseEnter={() => light(node.task.key)}
                onMouseLeave={clearSoon}
                onFocus={() => light(node.task.key)}
                onBlur={clearSoon}
                style={{
                  left: node.x,
                  top: node.y,
                  width: nw,
                  height: nh,
                  opacity: distance === undefined ? undefined : strength(distance),
                }}
                className={cn(
                  NODE,
                  'data-[lit=true]:border-primary/60 data-[lit=true]:bg-primary/10',
                  node.task.state.category === 'active' && 'border-c-active ring-1 ring-c-active',
                  id === selected && 'outline-2 outline-offset-1 outline-ring',
                )}
              >
                <span className="truncate text-sm leading-snug font-medium">{node.task.title}</span>
                <span className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <span className={cn('size-2 shrink-0 rounded-full', DOT[node.task.state.category])} />
                  {`${shortIdOf(node.task, data.sources)} · ${node.task.state.status}`}
                </span>
              </button>
            )
          })}
        </div>
      </div>
    </>
  )
}
