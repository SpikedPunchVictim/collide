// Unit tests for optional cross-OS notifications settings tab (ts-0332-mz).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import {
  NotificationsTab,
  defaultNotificationPrefs,
  readNotificationPrefs,
  validateWebhookUrl,
  writeNotificationPrefs,
} from '../src/settings/NotificationsTab.tsx'
import { SettingsPage } from '../src/settings/SettingsPage.tsx'
import type { OwnerClient } from '../src/owner/index.ts'

describe('NotificationsTab settings (optional, cross-OS)', () => {
  test('defaults to disabled (strictly opt-in) and persists updates cleanly', () => {
    const defaults = defaultNotificationPrefs()
    expect(defaults.enabled).toBe(false)
    expect(defaults.osNative).toBe(true)
    expect(defaults.showTaskTitles).toBe(false)

    const bag = new Map<string, string>()
    const store = {
      getItem: (k: string) => bag.get(k) ?? null,
      setItem: (k: string, v: string) => {
        bag.set(k, v)
      },
    }
    writeNotificationPrefs({ ...defaults, enabled: true, webhookUrl: 'https://hooks.example.com/c' }, store)
    const loaded = readNotificationPrefs(store)
    expect(loaded.enabled).toBe(true)
    expect(loaded.webhookUrl).toBe('https://hooks.example.com/c')
  })

  test('validates webhook URLs cleanly', () => {
    expect(validateWebhookUrl('')).toBeNull()
    expect(validateWebhookUrl('https://hooks.example.com/collide')).toBeNull()
    expect(validateWebhookUrl('http://localhost:8080/hook')).toBeNull()
    expect(validateWebhookUrl('ftp://invalid.example.com')).not.toBeNull()
    expect(validateWebhookUrl('not a url')).not.toBeNull()
  })

  test('renders opt-in toggle, all five event triggers, and webhook controls inside Settings', () => {
    const html = renderToString(<NotificationsTab />)
    expect(html).toContain('Enable notifications')
    expect(html).toContain('Show task titles in notifications and the menu bar')
    expect(html).toContain('off by default')
    expect(html).toContain('Needs human input')
    expect(html).toContain('Prompt cache expiring soon')
    expect(html).toContain('Budget cap reached')
    expect(html).toContain('Ready to review')
    expect(html).toContain('Run failed')
    expect(html).toContain('Webhook URL')

    const owner = { rpc: () => new Promise(() => {}) } as unknown as OwnerClient
    const pageHtml = renderToString(
      <SettingsPage owner={owner} boardId="b-1" boardName="collide" sources={[]} onBack={() => {}} />,
    )
    expect(pageHtml).toContain('Notifications')
  })
})
