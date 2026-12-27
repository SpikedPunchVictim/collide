// View tests for DeskPill (ts-0498-hb).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { DeskPill } from '../src/desk/DeskPill.tsx'

describe('DeskPill', () => {
  test('renders Ask the Desk button with Share view checkbox and context summary tooltip', () => {
    const html = renderToString(
      <DeskPill
        contextInput={{
          page: 'tasks',
          boardId: 'b-alpha',
          viewName: 'Ready work',
          visibleTaskKeys: ['plan:ts-0001-aa', 'plan:ts-0002-bb'],
          openTaskKey: 'plan:ts-0001-aa',
        }}
        onOpenDesk={() => {}}
      />,
    )
    expect(html).toContain('Ask the Desk')
    expect(html).toContain('Share view')
    expect(html).toContain('type="checkbox"')
    expect(html).toContain('checked=""')
    expect(html).toContain('Ready work')
    expect(html).toContain('2 tasks')
    expect(html).toContain('plan:ts-0001-aa')
  })
})
