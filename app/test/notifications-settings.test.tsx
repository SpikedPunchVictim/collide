// Unit tests for optional cross-OS notifications settings tab (ts-0332-mz).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import {
  NotificationsTab,
  defaultNotificationPrefs,
  loadShellNotificationPrefs,
  mergeShellNotificationPrefs,
  readNotificationPrefs,
  resetShellNotificationPrefs,
  runNotificationChange,
  saveShellNotificationPrefs,
  validateWebhookUrl,
  writeNotificationPrefs,
} from '../src/settings/NotificationsTab.tsx'
import { SettingsPage } from '../src/settings/SettingsPage.tsx'
import { INTERNAL_ERROR, METHOD_NOT_FOUND, type OwnerClient, OwnerError } from '../src/owner/index.ts'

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

  test('hydrates shell notification prefs over stale localStorage and falls back outside shell', async () => {
    const bag = new Map<string, string>()
    const store = {
      getItem: (k: string) => bag.get(k) ?? null,
      setItem: (k: string, v: string) => {
        bag.set(k, v)
      },
    }
    writeNotificationPrefs(
      {
        ...defaultNotificationPrefs(),
        enabled: true,
        showTaskTitles: true,
        webhookUrl: 'https://hooks.example.com/local',
      },
      store,
    )

    const shellOwner = {
      rpc: async (method: string) => {
        if (method === 'shell.get_notifications') {
          return {
            enabled: false,
            os_native: true,
            show_task_titles: false,
            events: ['ready_to_review'],
          }
        }
        throw new Error(`unexpected ${method}`)
      },
    } as unknown as OwnerClient
    const hydrated = await loadShellNotificationPrefs(shellOwner, store)
    expect(hydrated).not.toBeNull()
    expect(hydrated?.enabled).toBe(false)
    expect(hydrated?.showTaskTitles).toBe(false)
    expect(hydrated?.events.ready_to_review).toBe(true)
    expect(hydrated?.events.needs_human_input).toBe(false)
    expect(hydrated?.webhookUrl).toBe('https://hooks.example.com/local')

    const merged = mergeShellNotificationPrefs({
      enabled: true,
      os_native: false,
      show_task_titles: true,
      events: ['run_failed'],
    })
    expect(merged.enabled).toBe(true)
    expect(merged.osNative).toBe(false)
    expect(merged.showTaskTitles).toBe(true)
    expect(merged.events.run_failed).toBe(true)
    expect(merged.events.cache_expiring).toBe(false)

    const nonShellOwner = {
      rpc: async () => {
        throw new Error('method not found')
      },
    } as unknown as OwnerClient
    expect(await loadShellNotificationPrefs(nonShellOwner, store)).toBeNull()
  })

  test('resetShellNotificationPrefs sends disabled defaults with task titles off', async () => {
    const calls: { method: string; params: unknown }[] = []
    const owner = {
      rpc: async (method: string, params?: unknown) => {
        calls.push({ method, params })
        return {}
      },
    } as unknown as OwnerClient
    await resetShellNotificationPrefs(owner)
    expect(calls).toEqual([
      {
        method: 'shell.set_notifications',
        params: {
          enabled: false,
          os_native: true,
          show_task_titles: false,
          events: ['needs_human_input', 'cache_expiring', 'budget_cap_hit', 'ready_to_review', 'run_failed'],
        },
      },
    ])
  })

  test('saveShellNotificationPrefs tolerates METHOD_NOT_FOUND but propagates INTERNAL_ERROR', async () => {
    const prefs = { ...defaultNotificationPrefs(), enabled: true }

    const nonShellOwner = {
      rpc: async () => {
        throw new OwnerError(METHOD_NOT_FOUND, 'method not found')
      },
    } as unknown as OwnerClient
    await expect(saveShellNotificationPrefs(nonShellOwner, prefs)).resolves.toBeUndefined()

    const failingOwner = {
      rpc: async () => {
        throw new OwnerError(INTERNAL_ERROR, 'permission denied writing notifications.json')
      },
    } as unknown as OwnerClient
    await expect(saveShellNotificationPrefs(failingOwner, prefs)).rejects.toMatchObject({
      code: INTERNAL_ERROR,
      message: 'permission denied writing notifications.json',
    })
  })

  test('runNotificationChange reports Saved only on success and surfaces INTERNAL_ERROR failures', async () => {
    const next = { ...defaultNotificationPrefs(), enabled: true }
    const events: string[] = []

    // Synchronous void onChange completes synchronously.
    runNotificationChange(next, () => {}, {
      onPending: () => events.push('pending'),
      onSuccess: () => events.push('success'),
      onFailure: (msg) => events.push(`failure:${msg}`),
    })
    expect(events).toEqual(['success'])

    // Async INTERNAL_ERROR rejection never reports success and surfaces the error message.
    const asyncEvents: string[] = []
    const failingOwner = {
      rpc: async () => {
        throw new OwnerError(INTERNAL_ERROR, 'disk full')
      },
    } as unknown as OwnerClient
    await runNotificationChange(next, (p) => saveShellNotificationPrefs(failingOwner, p), {
      onPending: () => asyncEvents.push('pending'),
      onSuccess: () => asyncEvents.push('success'),
      onFailure: (msg) => asyncEvents.push(`failure:${msg}`),
    })
    expect(asyncEvents).toEqual(['pending', 'failure:disk full'])

    // Async METHOD_NOT_FOUND still resolves as tolerated.
    const fallbackEvents: string[] = []
    const nonShellOwner = {
      rpc: async () => {
        throw new OwnerError(METHOD_NOT_FOUND, 'method not found')
      },
    } as unknown as OwnerClient
    await runNotificationChange(next, (p) => saveShellNotificationPrefs(nonShellOwner, p), {
      onPending: () => fallbackEvents.push('pending'),
      onSuccess: () => fallbackEvents.push('success'),
      onFailure: (msg) => fallbackEvents.push(`failure:${msg}`),
    })
    expect(fallbackEvents).toEqual(['pending', 'success'])
  })
})
