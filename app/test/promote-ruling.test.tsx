// Unit tests for PromoteRulingDialog (ts-0331-jy).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { PromoteRulingDialog } from '../src/runs/PromoteRulingDialog.tsx'

describe('PromoteRulingDialog', () => {
  test('renders editable rule preview, default CLAUDE.md target, and save/cancel controls', () => {
    const html = renderToString(
      <PromoteRulingDialog
        sourceLabel="finding f-4"
        initialRule="Always keep collide-core sans-IO."
        onConfirm={async () => null}
        onClosed={() => {}}
      />,
    )
    expect(html).toContain('Save to repo instructions')
    expect(html).toContain('finding f-4')
    expect(html).toContain('CLAUDE.md')
    expect(html).toContain('Always keep collide-core sans-IO.')
    expect(html).toContain('Save rule')
    expect(html).toContain('Cancel')
  })
})
