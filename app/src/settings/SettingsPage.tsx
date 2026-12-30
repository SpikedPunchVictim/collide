// The Settings page (ts-0193-gk; note 12 of the board mock): a title band (ts-0306-ea) with Back to the board, and
// seven tabs. General is the table of every setting with its layer; Packs lists the board's packs and adds one; Secrets
// shows Set or Not set and sets one into the keychain; Agents (ts-0210-mz) has a card for each agent and writes each
// field as it is set, through its own controller; Notifications (ts-0332-mz), Power (Stay awake, ts-0337-aw) and Storage (ts-0560-cc) follow. The page reads `config.get` (with its
// problems in the answer, so a bad value shows on its row) and `config.pack_list` each time it opens, and again after
// a change.
import { type ReactNode, useCallback, useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { ListState } from '../components/list-state.tsx'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import type { SourceDecl } from '../tasks/types.ts'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import { TitleBand } from '../frame/TitleBand.tsx'
import { AddPackWindow } from './AddPackWindow.tsx'
import { AgentsTab } from './AgentsTab.tsx'
import { AppearanceChoice } from './AppearanceChoice.tsx'
import { DaemonLogTab } from './DaemonLogTab.tsx'
import { GeneralTab } from './GeneralTab.tsx'
import { HostsTab } from './HostsTab.tsx'
import {
  NotificationsTab,
  type NotificationPrefs,
  loadShellNotificationPrefs,
  saveShellNotificationPrefs,
} from './NotificationsTab.tsx'
import { PacksTab } from './PacksTab.tsx'
import { PowerTab } from './PowerTab.tsx'
import { SecretWindow } from './SecretWindow.tsx'
import { SecretsTab } from './SecretsTab.tsx'
import { StorageTab } from './StorageTab.tsx'
import type { Listing, Pack, SecretRow } from './model.ts'

/** The nine tabs of the page, by the id each has. */
export type SettingsTabId = 'general' | 'hosts' | 'packs' | 'secrets' | 'agents' | 'notifications' | 'power' | 'storage' | 'log'

export interface SettingsPageProps {
  readonly owner: OwnerClient
  /** The board the settings are for. Null when none is open. */
  readonly boardId: string | null
  readonly boardName: string | null
  /** The Tasks page's sources, which say how many statuses a pack's tasks have. */
  readonly sources: readonly SourceDecl[]
  readonly onBack: () => void
  /**
   * The tab the page opens on, and the sign that something sent the person here (ts-0286-mn): the page then takes the
   * focus. The tabs are not controlled, so a new request is a new page: the caller changes its `key`.
   */
  readonly initialTab?: SettingsTabId
  /** How long a read runs before its loading bars are drawn (ts-0310-dt); a test passes 0. */
  readonly loadingDelayMs?: number
}

/** One read: still going, or what came, or the daemon's words for why not. */
type Read<T> = { readonly state: 'loading' } | { readonly state: 'ready'; readonly value: T } | Failed
interface Failed {
  readonly state: 'failed'
  readonly message: string
}

const LOADING = { state: 'loading' } as const

async function read<T>(ask: () => Promise<T>): Promise<Read<T>> {
  try {
    return { state: 'ready', value: await ask() }
  } catch (failure) {
    return { state: 'failed', message: toOwnerError(failure).message }
  }
}

export function SettingsPage({
  owner,
  boardId,
  boardName,
  sources,
  onBack,
  initialTab,
  loadingDelayMs,
}: SettingsPageProps) {
  const [listing, setListing] = useState<Read<Listing>>(LOADING)
  const [packs, setPacks] = useState<Read<readonly Pack[]>>(LOADING)
  const [secret, setSecret] = useState<SecretRow | null>(null)
  const [adding, setAdding] = useState(false)
  const [shellNotifications, setShellNotifications] = useState<NotificationPrefs | null>(null)

  useEffect(() => {
    let active = true
    void loadShellNotificationPrefs(owner).then((loaded) => {
      if (active && loaded !== null) setShellNotifications(loaded)
    })
    return () => {
      active = false
    }
  }, [owner])

  // Sent here from another place, the person is at the page's head: the box that sent them has shut.
  const heading = useRef<HTMLHeadingElement>(null)
  const sent = initialTab !== undefined
  useEffect(() => {
    if (sent) heading.current?.focus()
  }, [sent])

  const load = useCallback(async () => {
    if (boardId === null) return
    const [got, listed] = await Promise.all([
      read(() => owner.rpc('config.get', { board: boardId, with_problems: true })),
      read(async () => (await owner.rpc('config.pack_list', { board: boardId })).packs),
    ])
    setListing(got)
    setPacks(listed)
  }, [owner, boardId])
  useEffect(() => {
    void load()
  }, [load])

  // The value is passed through and never kept. The daemon's answer to a refusal is shown as it is.
  const saveSecret = async (row: SecretRow, value: string): Promise<string | null> => {
    try {
      await owner.rpc('config.set', { board: boardId, key: row.key, value, layer: 'user', secret: true })
    } catch (failure) {
      return toOwnerError(failure).message
    }
    void load()
    return null
  }

  // One of the person's own settings (Stay awake, ts-0337-aw): the daemon's words when it refused, or null.
  const saveSetting = async (key: string, value: unknown): Promise<string | null> => {
    try {
      await owner.rpc('config.set', { board: boardId, key, value, layer: 'user', secret: false })
    } catch (failure) {
      return toOwnerError(failure).message
    }
    void load()
    return null
  }

  // Only METHOD_NOT_FOUND (non-shell previews/tests) is tolerated; other failures propagate so the tab never shows Saved.
  const saveNotifications = useCallback(
    async (prefs: NotificationPrefs) => {
      await saveShellNotificationPrefs(owner, prefs)
      setShellNotifications(prefs)
    },
    [owner],
  )

  return (
    <>
      <TitleBand
        name="Settings"
        scope={boardName === null ? 'Choices for this board and for you' : `Choices for ${boardName} and for you`}
        headingRef={heading}
        action={
          <Button size="sm" onClick={onBack}>
            Back to the board
          </Button>
        }
      />
      <Card aria-label="Settings" className="mx-auto w-full max-w-5xl gap-0 p-0">
        {boardId === null ? (
          <div className="flex flex-col gap-2">
            <p className="p-4 text-muted-foreground">Open a board to see its settings.</p>
            <DaemonLogTab owner={owner} />
          </div>
        ) : (
          <Tabs defaultValue={initialTab ?? 'general'} className="gap-0">
            <TabsList variant="line" aria-label="Settings pages" className="px-4">
              <TabsTrigger value="general">General</TabsTrigger>
              <TabsTrigger value="hosts">Hosts</TabsTrigger>
              <TabsTrigger value="packs">Packs</TabsTrigger>
              <TabsTrigger value="secrets">Secrets</TabsTrigger>
              <TabsTrigger value="agents">Agents</TabsTrigger>
              <TabsTrigger value="notifications">Notifications</TabsTrigger>
              <TabsTrigger value="power">Power</TabsTrigger>
              <TabsTrigger value="storage">Storage</TabsTrigger>
              <TabsTrigger value="log">Daemon log</TabsTrigger>
            </TabsList>
            <TabsContent value="general">
              <AppearanceChoice />
              <Reading what={listing} name="the settings" retry={load} delayMs={loadingDelayMs}>
                {(value) => <GeneralTab listing={value} />}
              </Reading>
            </TabsContent>
            <TabsContent value="hosts">
              <HostsTab owner={owner} boardId={boardId} loadingDelayMs={loadingDelayMs} onChanged={() => void load()} />
            </TabsContent>
            <TabsContent value="packs">
              <Reading what={packs} name="the packs" retry={load} delayMs={loadingDelayMs}>
                {(value) => <PacksTab packs={value} sources={sources} onAdd={() => setAdding(true)} />}
              </Reading>
            </TabsContent>
            <TabsContent value="secrets">
              <Reading what={listing} name="the secrets" retry={load} delayMs={loadingDelayMs}>
                {(value) => <SecretsTab listing={value} onSet={setSecret} />}
              </Reading>
            </TabsContent>
            <TabsContent value="agents">
              <AgentsTab owner={owner} boardId={boardId} onChanged={() => void load()} />
            </TabsContent>
            <TabsContent value="notifications">
              <NotificationsTab
                initialPrefs={shellNotifications ?? undefined}
                shellPrefs={shellNotifications}
                onChange={saveNotifications}
              />
            </TabsContent>
            <TabsContent value="power">
              <Reading what={listing} name="the settings" retry={load} delayMs={loadingDelayMs}>
                {(value) => <PowerTab listing={value} onSet={saveSetting} />}
              </Reading>
            </TabsContent>
            <TabsContent value="storage">
              <StorageTab owner={owner} boardId={boardId} loadingDelayMs={loadingDelayMs} />
            </TabsContent>
            <TabsContent value="log">
              <DaemonLogTab owner={owner} />
            </TabsContent>
          </Tabs>
        )}
        {secret === null ? null : (
          <SecretWindow
            name={secret.name}
            onSave={(value) => saveSecret(secret, value)}
            onClosed={() => setSecret(null)}
          />
        )}
        {adding ? <AddPackWindow owner={owner} onAdded={() => void load()} onClosed={() => setAdding(false)} /> : null}
      </Card>
    </>
  )
}

/**
 * A read's page when it has come; while it is on the way, the loading state (after its delay); when it failed, the
 * error state with the daemon's words and Retry (ts-0310-dt; note 106).
 */
export function Reading<T>({
  what,
  name,
  retry,
  delayMs,
  children,
}: {
  what: Read<T>
  /** What is read, as a sentence names it: "the packs". */
  name: string
  retry: () => Promise<void>
  delayMs?: number
  children: (value: T) => ReactNode
}) {
  if (what.state === 'loading') {
    return (
      <div className="p-4">
        <ListState kind="loading" label={`Loading ${name}`} delayMs={delayMs} />
      </div>
    )
  }
  if (what.state === 'failed') {
    return (
      <div className="p-4">
        <ListState
          kind="error"
          title={`${name.charAt(0).toUpperCase()}${name.slice(1)} could not be read.`}
          reason={what.message}
          onRetry={() => void retry()}
        />
      </div>
    )
  }
  return children(what.value)
}
