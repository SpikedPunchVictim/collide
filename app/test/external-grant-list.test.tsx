// View tests for ExternalGrantList (ts-0504-sg).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { ExternalGrantList } from '../src/runs/ExternalGrantList.tsx'

describe('ExternalGrantList', () => {
  test('lists every requested external action, branch scope, and no-force notice', () => {
    const html = renderToString(
      <ExternalGrantList
        grants={[
          { host: 'github.com', target: 'owner/repo', effect: 'push', sign_in: 'gh-default', branches: ['feat/demo'] },
          { host: 'api.example.com', target: 'alerts', effect: 'message', sign_in: 'bot-default', branches: [] },
        ]}
      />,
    )
    expect(html).toContain('approves these for this run only')
    expect(html).toContain('never allow force push')
    expect(html).toContain('Push branch')
    expect(html).toContain('github.com')
    expect(html).toContain('branches: feat/demo')
    expect(html).toContain('Send message')
    expect(html).toContain('api.example.com')
  })
})
