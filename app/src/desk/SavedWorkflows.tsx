// Saved reusable workflows picker (ts-0505-rw): lists workflows saved via `workflow.save_template` with their last
// run outcome and required parameters to fill in before reuse. Grants are never saved and are re-approved per launch.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import type * as G from '../owner/generated.ts'

export interface SavedWorkflowsProps {
  readonly templates: readonly G.WorkflowTemplateWireOutput[]
  /** Absent where a saved workflow cannot be launched: the list is then read-only. */
  readonly onUse?: (template: G.WorkflowTemplateWireOutput, values: Readonly<Record<string, string>>) => void
}

export function missingTemplateParams(
  template: G.WorkflowTemplateWireOutput,
  values: Readonly<Record<string, string>>,
): readonly string[] {
  return (template.params ?? []).filter((param) => (values[param] ?? '').trim() === '')
}

export function SavedWorkflows({ templates, onUse }: SavedWorkflowsProps) {
  const [selectedName, setSelectedName] = useState<string | null>(null)
  const [values, setValues] = useState<Record<string, string>>({})
  if (templates.length === 0) return null
  const picked = templates.find((t) => t.name === selectedName) ?? null
  const missing = picked === null ? [] : missingTemplateParams(picked, values)
  return (
    <section aria-label="Saved workflows" className="flex flex-col gap-2 rounded-md border bg-muted/30 p-2.5 text-xs">
      <div className="font-semibold">Saved workflows</div>
      {onUse === undefined ? (
        <div className="text-muted-foreground">
          Launching a saved workflow is not built yet. This run uses the workflow chosen above.
        </div>
      ) : null}
      <ul className="flex flex-col gap-1.5">
        {templates.map((template) => (
          <li key={template.name} className="flex flex-wrap items-center gap-2 rounded border bg-card px-2 py-1.5">
            <span className="font-mono font-medium">{template.name}</span>
            <span className="text-muted-foreground">
              {template.last_outcome ?? 'No outcome recorded yet'}
            </span>
            <span className="ml-auto flex items-center gap-1.5">
              {(template.params ?? []).length === 0 ? null : (
                <span className="text-muted-foreground">{`Params: ${(template.params ?? []).join(', ')}`}</span>
              )}
              {onUse === undefined ? null : (
                <Button
                  type="button"
                  size="sm"
                  variant={selectedName === template.name ? 'secondary' : 'outline'}
                  onClick={() => {
                    setSelectedName(selectedName === template.name ? null : template.name)
                    setValues({})
                  }}
                >
                  Use
                </Button>
              )}
            </span>
          </li>
        ))}
      </ul>
      {picked === null || onUse === undefined ? null : (
        <div className="flex flex-col gap-2 rounded border bg-card p-2">
          <div className="text-muted-foreground">
            {`Fill values for "${picked.name}". External grants are not saved and are approved at each launch.`}
          </div>
          {(picked.params ?? []).map((param) => (
            <label key={param} className="flex items-center gap-2">
              <span className="w-24 font-mono">{param}</span>
              <Input
                aria-label={`Value for ${param}`}
                value={values[param] ?? ''}
                onChange={(event) => setValues((now) => ({ ...now, [param]: event.target.value }))}
                placeholder={`Enter ${param}`}
              />
            </label>
          ))}
          <div className="flex justify-end">
            <Button
              type="button"
              size="sm"
              disabled={missing.length > 0}
              onClick={() => onUse(picked, values)}
            >
              Load workflow
            </Button>
          </div>
        </div>
      )}
    </section>
  )
}
