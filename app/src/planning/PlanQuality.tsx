// The Quality tab of an open plan (ts-0437-ay; 0.11, Plan…): the coverage map, the Decision log and the Assumption
// ledger, as the files say them. It writes nothing.
import { tailOf } from '../tasks/model.ts'
import type { TasksData, Task } from '../tasks/types.ts'
import { Part, linkClass } from './Part.tsx'
import { type FeatureRow, isTask, namedBy } from './model.ts'

export interface PlanQualityProps {
  readonly plan: Task
  /** The plan's own features. */
  readonly features: readonly FeatureRow[]
  readonly data: TasksData
  readonly onOpenTask: (key: string) => void
}

type Evidence = NonNullable<Task['decisions']>[number]['evidence']

const rowClass = 'border-t py-1.5 first:border-t-0'
const Note = ({ children }: { readonly children: string }) => (
  <span className="block text-sm text-muted-foreground">{children}</span>
)
const Nothing = ({ children }: { readonly children: string }) => (
  <p className="text-sm text-muted-foreground">{children}</p>
)

export function PlanQuality({ plan, features, data, onOpenTask }: PlanQualityProps) {
  const find = namedBy(plan, data)
  const decisions = plan.decisions ?? []
  const assumptions = plan.assumptions ?? []
  const problems = plan.partProblems ?? []
  const loose = plan.coverage?.tasksWithoutFeature ?? []

  /** A name that opens its item, or plain words when the board holds no such item. */
  const item = (id: string, words: string = id) => {
    const found = find(id)
    return found === undefined ? (
      <span>{words}</span>
    ) : (
      <button type="button" className={linkClass} title={found.title} onClick={() => onOpenTask(found.key)}>
        {words}
      </button>
    )
  }
  const cited = (evidence: Evidence) =>
    evidence.length === 0 ? null : (
      <span className="flex flex-wrap gap-x-2 text-sm">
        <span className="text-muted-foreground">Evidence:</span>
        {evidence.map((each, at) => (
          // The same piece can be written twice.
          <span key={`${at} ${each.target}`}>
            {each.kind === 'path' ? each.target : item(each.proposal ?? each.target, each.target)}
            {each.status == null ? null : <span className="text-muted-foreground">{` (${each.status})`}</span>}
          </span>
        ))}
      </span>
    )

  return (
    <>
      {problems.length === 0 ? null : (
        <Part title="Lines that did not read">
          <ul className="text-sm">
            {problems.map((each) => (
              <li key={`${each.line} ${each.reason}`}>{`${each.part}, line ${each.line}: ${each.reason}`}</li>
            ))}
          </ul>
        </Part>
      )}
      <Part title="Coverage map">
        {features.length === 0 && loose.length === 0 ? <Nothing>No parts yet.</Nothing> : null}
        <ul>
          {features.map((row) => {
            const tasks = row.tasks.filter((task) => {
              const found = find(task.key)
              return found === undefined || (isTask(found) && found.state.category !== 'dropped')
            })
            return (
              <li key={row.id} data-coverage={row.featureId} className={rowClass}>
                {`${row.featureId} ${row.title}`}
                <span className="flex flex-wrap gap-x-2 text-sm">
                  {tasks.length === 0 ? <span className="text-waiting">no task</span> : null}
                  {tasks.map((task) => (
                    <span key={task.key}>{item(task.key, task.shortId ?? tailOf(task.key))}</span>
                  ))}
                </span>
              </li>
            )
          })}
          {loose.map((id) => (
            <li key={id} data-coverage={id} className={rowClass}>
              {item(id, find(id)?.title ?? id)}
              <span className="block text-sm text-waiting">no feature</span>
            </li>
          ))}
        </ul>
      </Part>
      <Part title="Decision log">
        {decisions.length === 0 ? <Nothing>No decisions yet.</Nothing> : null}
        <ul>
          {decisions.map((each) => (
            <li key={each.id} data-decision={each.id} className={rowClass}>
              {`${each.id} ${each.title}`}
              <Note>{each.text}</Note>
              {each.passedOn.length === 0 ? null : <Note>{`Passed on: ${each.passedOn.join('; ')}`}</Note>}
              {cited(each.evidence)}
              {each.revisitIf == null ? null : <Note>{`Revisit if: ${each.revisitIf}`}</Note>}
              {each.confidence == null ? null : <Note>{`Confidence: ${each.confidence}`}</Note>}
            </li>
          ))}
        </ul>
      </Part>
      <Part title="Assumption ledger">
        {assumptions.length === 0 ? <Nothing>No assumptions yet.</Nothing> : null}
        <ul>
          {assumptions.map((each) => (
            <li key={each.id} data-assumption={each.id} className={rowClass}>
              {`${each.id} ${each.title}`}
              <span className="ml-2 text-sm text-muted-foreground">{each.state}</span>
              <Note>{each.text}</Note>
              {cited(each.evidence)}
              {each.spike == null ? null : (
                <span className="block text-sm">
                  <span className="text-muted-foreground">Spike: </span>
                  {item(each.spike, tailOf(each.spike))}
                  {each.spikeStatus == null ? null : (
                    <span className="text-muted-foreground">{` (${each.spikeStatus})`}</span>
                  )}
                </span>
              )}
            </li>
          ))}
        </ul>
      </Part>
    </>
  )
}
