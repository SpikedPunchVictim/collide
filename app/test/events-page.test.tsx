// Unit tests for EventsPage and URL safety (ts-0506-ev).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { EventsPage, isSafeEventUrl } from '../src/events/EventsPage.tsx'

describe('EventsPage', () => {
  test('allows only http and https links', () => {
    expect(isSafeEventUrl('https://github.com/org/repo/pull/1')).toBe(true)
    expect(isSafeEventUrl('http://localhost:3000')).toBe(true)
    expect(isSafeEventUrl('javascript:alert(1)')).toBe(false)
    expect(isSafeEventUrl('data:text/html,<script>alert(1)</script>')).toBe(false)
    expect(isSafeEventUrl('not a url')).toBe(false)
  })

  test('renders empty, error, and populated states with unseen badge', () => {
    expect(renderToString(<EventsPage events={[]} />)).toContain('No events yet.')
    expect(renderToString(<EventsPage events={[]} error="disk full" />)).toContain('Events could not be read.')

    const html = renderToString(
      <EventsPage
        lastSeenMs={1000}
        events={[
          {
            id: 'ev-1',
            title: 'Opened PR #12',
            label: 'pull-request',
            confirmedRecord: 'rec-1',
            postedAtMs: 2000,
            poster: { kind: 'desk' },
          },
        ]}
      />,
    )
    expect(html).toContain('Opened PR #12')
    expect(html).toContain('pull-request')
    expect(html).toContain('Confirmed')
    expect(html).toContain('1 new')
  })
})
