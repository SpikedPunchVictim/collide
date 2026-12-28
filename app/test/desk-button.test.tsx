import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { DeskButton } from '../src/desk/DeskButton.tsx'

const draw = (phase: 'run' | 'idle', unread: boolean) =>
  renderToString(<DeskButton open={false} ask={{ phase, unread }} onToggle={() => {}} />)

describe('the Desk button of the top bar', () => {
  test('is quiet when no ask runs or failed', () => {
    expect(draw('idle', false)).not.toContain('role="img"')
  })

  test('says an ask runs while the dock that holds the box is shut', () => {
    expect(draw('run', false)).toContain('aria-label="An ask is running"')
  })

  test('says the last ask failed', () => {
    expect(draw('idle', true)).toContain('aria-label="The last board ask failed"')
  })
})
