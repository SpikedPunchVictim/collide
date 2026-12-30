// Optional notifications settings tab (ts-0332-mz): strictly opt-in master toggle (OFF by default), cross-OS native
// desktop notification toggle (macOS first, Linux/Windows ready), per-event triggers, and optional outbound webhook.
import { useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { METHOD_NOT_FOUND, type OwnerClient, toOwnerError } from '../owner/index.ts'

export type NotificationEventKey =
  | 'needs_human_input'
  | 'cache_expiring'
  | 'budget_cap_hit'
  | 'ready_to_review'
  | 'run_failed'

export const NOTIFICATION_EVENTS: readonly {
  readonly key: NotificationEventKey
  readonly label: string
  readonly description: string
}[] = [
  {
    key: 'needs_human_input',
    label: 'Needs human input',
    description: 'Permission requests, host asks, and ask_human decisions waiting for you.',
  },
  {
    key: 'cache_expiring',
    label: 'Prompt cache expiring soon (<10m)',
    description: 'Alerts before a paused session loses its warm 1-hour prompt cache.',
  },
  {
    key: 'budget_cap_hit',
    label: 'Budget cap reached',
    description: 'A phase paused because it reached its configured USD budget cap.',
  },
  {
    key: 'ready_to_review',
    label: 'Ready to review',
    description: 'A run finished and its diff is waiting for you to accept or send back.',
  },
  {
    key: 'run_failed',
    label: 'Run failed',
    description: 'A phase or run failed unexpectedly and needs attention.',
  },
]

export interface NotificationPrefs {
  readonly enabled: boolean
  readonly osNative: boolean
  readonly showTaskTitles: boolean
  readonly events: Readonly<Record<NotificationEventKey, boolean>>
  readonly webhookUrl: string
  readonly webhookHeader: string
}

export function defaultNotificationPrefs(): NotificationPrefs {
  return {
    enabled: false,
    osNative: true,
    showTaskTitles: false,
    events: {
      needs_human_input: true,
      cache_expiring: true,
      budget_cap_hit: true,
      ready_to_review: true,
      run_failed: true,
    },
    webhookUrl: '',
    webhookHeader: 'X-Collide-Secret',
  }
}

const STORAGE_KEY = 'collide.notifications.v1'

export function readNotificationPrefs(storage?: Pick<Storage, 'getItem'> | null): NotificationPrefs {
  const base = defaultNotificationPrefs()
  const store = storage ?? (typeof localStorage === 'undefined' ? null : localStorage)
  if (store === null) return base
  try {
    const raw = store.getItem(STORAGE_KEY)
    if (raw === null) return base
    const parsed = JSON.parse(raw) as Partial<NotificationPrefs>
    return {
      enabled: parsed.enabled === true,
      osNative: parsed.osNative !== false,
      showTaskTitles: parsed.showTaskTitles === true,
      events: { ...base.events, ...(parsed.events ?? {}) },
      webhookUrl: typeof parsed.webhookUrl === 'string' ? parsed.webhookUrl : '',
      webhookHeader: typeof parsed.webhookHeader === 'string' ? parsed.webhookHeader : base.webhookHeader,
    }
  } catch {
    return base
  }
}

export function writeNotificationPrefs(
  prefs: NotificationPrefs,
  storage?: Pick<Storage, 'setItem'> | null,
): void {
  const store = storage ?? (typeof localStorage === 'undefined' ? null : localStorage)
  if (store === null) return
  try {
    store.setItem(STORAGE_KEY, JSON.stringify(prefs))
  } catch {
    // Ignore storage quota or restricted-mode errors.
  }
}

export function validateWebhookUrl(url: string): string | null {
  const trimmed = url.trim()
  if (trimmed === '') return null
  try {
    const parsed = new URL(trimmed)
    if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
      return 'Webhook URL must start with https:// or http://.'
    }
    return null
  } catch {
    return 'Enter a valid webhook URL (for example https://hooks.example.com/collide).'
  }
}

export interface ShellNotificationPrefs {
  readonly enabled: boolean
  readonly os_native: boolean
  readonly show_task_titles: boolean
  readonly events: readonly string[]
}

export function mergeShellNotificationPrefs(
  shell: ShellNotificationPrefs,
  base: NotificationPrefs = defaultNotificationPrefs(),
): NotificationPrefs {
  const eventSet = new Set(shell.events)
  return {
    ...base,
    enabled: shell.enabled === true,
    osNative: shell.os_native !== false,
    showTaskTitles: shell.show_task_titles === true,
    events: {
      needs_human_input: eventSet.has('needs_human_input'),
      cache_expiring: eventSet.has('cache_expiring'),
      budget_cap_hit: eventSet.has('budget_cap_hit'),
      ready_to_review: eventSet.has('ready_to_review'),
      run_failed: eventSet.has('run_failed'),
    },
  }
}

export function toShellNotificationParams(prefs: NotificationPrefs): ShellNotificationPrefs {
  return {
    enabled: prefs.enabled,
    os_native: prefs.osNative,
    show_task_titles: prefs.showTaskTitles,
    events: NOTIFICATION_EVENTS.filter((ev) => prefs.events[ev.key]).map((ev) => ev.key),
  }
}

/** Reads notification preferences from the shell when available; returns `null` for non-shell previews/tests. */
export async function loadShellNotificationPrefs(
  owner: Pick<OwnerClient, 'rpc'>,
  storage?: Pick<Storage, 'getItem'> | null,
): Promise<NotificationPrefs | null> {
  try {
    const shell = await owner.rpc('shell.get_notifications')
    return mergeShellNotificationPrefs(shell, readNotificationPrefs(storage))
  } catch {
    return null
  }
}

/** Resets the shell's persisted notification preferences to disabled defaults (with task titles off). */
export async function resetShellNotificationPrefs(owner: Pick<OwnerClient, 'rpc'>): Promise<void> {
  try {
    await owner.rpc('shell.set_notifications', toShellNotificationParams(defaultNotificationPrefs()))
  } catch {
    // Non-shell owners (browser preview, unit tests) do not expose a tray notifier.
  }
}

/** Writes notification preferences to the shell; ignores only `METHOD_NOT_FOUND` for non-shell owners. */
export async function saveShellNotificationPrefs(
  owner: Pick<OwnerClient, 'rpc'>,
  prefs: NotificationPrefs,
): Promise<void> {
  try {
    await owner.rpc('shell.set_notifications', toShellNotificationParams(prefs))
  } catch (failure) {
    const err = toOwnerError(failure)
    if (err.code === METHOD_NOT_FOUND) return
    throw err
  }
}

export interface NotificationChangeHandlers {
  readonly onPending?: (next: NotificationPrefs) => void
  readonly onSuccess: (next: NotificationPrefs) => void
  readonly onFailure: (message: string) => void
}

/**
 * Runs `onChange` synchronously when it returns `void` and awaits it when it returns a Promise, calling `onSuccess`
 * only after persistence succeeds and `onFailure` on rejection or throw.
 */
export function runNotificationChange(
  next: NotificationPrefs,
  onChange: ((prefs: NotificationPrefs) => void | Promise<void>) | undefined,
  handlers: NotificationChangeHandlers,
  isCurrent: () => boolean = () => true,
): void | Promise<void> {
  let result: void | Promise<void>
  try {
    result = onChange?.(next)
  } catch (failure) {
    if (isCurrent()) handlers.onFailure(toOwnerError(failure).message)
    return
  }

  if (result !== undefined && typeof (result as PromiseLike<void>).then === 'function') {
    handlers.onPending?.(next)
    return Promise.resolve(result).then(
      () => {
        if (isCurrent()) handlers.onSuccess(next)
      },
      (failure: unknown) => {
        if (isCurrent()) handlers.onFailure(toOwnerError(failure).message)
      },
    )
  }

  if (isCurrent()) handlers.onSuccess(next)
}

export interface NotificationsTabProps {
  readonly initialPrefs?: NotificationPrefs
  /** Hydrated state read from the shell; overrides localStorage for shell-owned fields until the person edits. */
  readonly shellPrefs?: NotificationPrefs | null
  readonly onChange?: (prefs: NotificationPrefs) => void | Promise<void>
}

export function NotificationsTab({ initialPrefs, shellPrefs = null, onChange }: NotificationsTabProps) {
  const [prefs, setPrefs] = useState<NotificationPrefs>(() => initialPrefs ?? shellPrefs ?? readNotificationPrefs())
  const [savedNote, setSavedNote] = useState<string | null>(null)
  const [saveError, setSaveError] = useState<string | null>(null)
  const edited = useRef(false)
  const saveSeq = useRef(0)
  const webhookUrlId = useId()
  const webhookHeaderId = useId()
  const urlProblem = validateWebhookUrl(prefs.webhookUrl)

  useEffect(() => {
    if (shellPrefs === null || edited.current) return
    setPrefs((prev) => ({
      ...shellPrefs,
      webhookUrl: prev.webhookUrl,
      webhookHeader: prev.webhookHeader,
    }))
  }, [shellPrefs])

  const apply = (next: NotificationPrefs) => {
    const prev = prefs
    const seq = ++saveSeq.current
    setSaveError(null)
    setSavedNote(null)
    void runNotificationChange(
      next,
      onChange,
      {
        onPending: (pending) => {
          setPrefs(pending)
        },
        onSuccess: (saved) => {
          edited.current = true
          setPrefs(saved)
          writeNotificationPrefs(saved)
          setSaveError(null)
          setSavedNote('Saved.')
        },
        onFailure: (message) => {
          setPrefs(prev)
          setSavedNote(null)
          setSaveError(message)
        },
      },
      () => seq === saveSeq.current,
    )
  }

  return (
    <div className="flex flex-col gap-4 p-4 text-sm">
      <div className="flex flex-col gap-1">
        <h2 className="text-base font-semibold">Notifications</h2>
        <p className="max-w-[75ch] text-muted-foreground">
          Notifications are strictly optional and off by default. Turn them on to get native desktop alerts (macOS
          today, designed for Linux and Windows backends too) or post JSON events to your own webhook.
        </p>
      </div>

      <label className="flex items-center gap-2.5 rounded-md border p-3 font-medium">
        <input
          type="checkbox"
          checked={prefs.enabled}
          onChange={(e) => apply({ ...prefs, enabled: e.target.checked })}
        />
        <span>Enable notifications</span>
      </label>

      <div className={prefs.enabled ? 'flex flex-col gap-4' : 'flex flex-col gap-4 opacity-50'}>
        <label className="flex items-center gap-2.5">
          <input
            type="checkbox"
            disabled={!prefs.enabled}
            checked={prefs.osNative}
            onChange={(e) => apply({ ...prefs, osNative: e.target.checked })}
          />
          <span>Native desktop notifications (OS notification center)</span>
        </label>

        <label className="flex items-start gap-2.5">
          <input
            type="checkbox"
            checked={prefs.showTaskTitles}
            onChange={(e) => apply({ ...prefs, showTaskTitles: e.target.checked })}
            className="mt-0.5"
          />
          <span>
            <span className="block font-medium">Show task titles in notifications and the menu bar</span>
            <span className="block text-xs text-muted-foreground">
              Off by default. Task titles can come from outside authors and notifications appear on the lock screen.
            </span>
          </span>
        </label>

        <fieldset aria-label="Notification triggers" className="flex flex-col gap-2 rounded-md border p-3">
          <legend className="px-1 text-xs font-medium text-muted-foreground">Events</legend>
          {NOTIFICATION_EVENTS.map((ev) => (
            <label key={ev.key} className="flex items-start gap-2.5">
              <input
                type="checkbox"
                disabled={!prefs.enabled}
                checked={prefs.events[ev.key]}
                onChange={(e) =>
                  apply({
                    ...prefs,
                    events: { ...prefs.events, [ev.key]: e.target.checked },
                  })
                }
                className="mt-0.5"
              />
              <span>
                <span className="block font-medium">{ev.label}</span>
                <span className="block text-xs text-muted-foreground">{ev.description}</span>
              </span>
            </label>
          ))}
        </fieldset>

        <div className="flex flex-col gap-2 rounded-md border p-3">
          <h3 className="text-xs font-medium text-muted-foreground">Outbound webhook (optional)</h3>
          <div className="flex flex-col gap-1">
            <label htmlFor={webhookUrlId} className="text-xs text-muted-foreground">
              Webhook URL
            </label>
            <Input
              id={webhookUrlId}
              disabled={!prefs.enabled}
              placeholder="https://hooks.example.com/collide"
              value={prefs.webhookUrl}
              onChange={(e) => setPrefs({ ...prefs, webhookUrl: e.target.value })}
            />
            {urlProblem === null ? null : (
              <p role="alert" className="text-xs text-destructive">
                {urlProblem}
              </p>
            )}
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor={webhookHeaderId} className="text-xs text-muted-foreground">
              Secret header name (store the secret value under the Secrets tab)
            </label>
            <Input
              id={webhookHeaderId}
              disabled={!prefs.enabled}
              placeholder="X-Collide-Secret"
              value={prefs.webhookHeader}
              onChange={(e) => setPrefs({ ...prefs, webhookHeader: e.target.value })}
            />
          </div>
          <div className="flex items-center gap-2 pt-1">
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={!prefs.enabled || urlProblem !== null}
              onClick={() => apply(prefs)}
            >
              Save webhook settings
            </Button>
            {savedNote === null ? null : <span className="text-xs text-muted-foreground">{savedNote}</span>}
          </div>
        </div>
      </div>
      {saveError === null ? null : (
        <p role="alert" className="whitespace-pre-wrap text-xs text-destructive">
          {saveError}
        </p>
      )}
    </div>
  )
}
