// View tests for GrantApprovalDialog (ts-0504-sg).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { GrantApprovalDialog } from '../src/runs/GrantApprovalDialog.tsx'

describe('GrantApprovalDialog', () => {
  test('lists every requested external action, branch scope, and no-force notice', () => {
    const html = renderToString(
      <GrantApprovalDialog
        launchId="launch-99"
        grants={[
          {
            host: 'github.com',
            target: 'owner/repo',
            effect: 'push',
            sign_in: 'gh-default',
            branches: ['feat/demo'],
          },
          {
            host: 'api.example.com',
            target: 'alerts',
            effect: 'message',
            sign_in: 'bot-default',
          },
        ]}
        onApprove={() => {}}
        onCancel={() => {}}
      />,
    )
    expect(html).toContain('Approve external actions for this launch')
    expect(html).toContain('launch-99')
    expect(html).toContain('never allow force push')
    expect(html).toContain('Push branch')
    expect(html).toContain('github.com')
    expect(html).toContain('branches: feat/demo')
    expect(html).toContain('Send message')
    expect(html).toContain('api.example.com')
    expect(html).toContain('Approve for this launch')
  })
})
