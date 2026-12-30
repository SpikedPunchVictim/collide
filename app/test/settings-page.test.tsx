import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import type { OwnerClient } from '../src/owner/index.ts'
import { GeneralTab } from '../src/settings/GeneralTab.tsx'
import { PackReview } from '../src/settings/PackReview.tsx'
import { PacksTab } from '../src/settings/PacksTab.tsx'
import { SecretsTab } from '../src/settings/SecretsTab.tsx'
import { SettingsPage, type SettingsTabId } from '../src/settings/SettingsPage.tsx'
import { PLAN, TRACKER } from './support/tasks-world.ts'
import { mockListing, pack, reviewed, settingsProblemsWorld } from './support/settings-world.ts'

// The tabs of the Settings page drawn to text (ts-0193-gk): the table with its badges and its struck value, problems in
// place, the secrets list, the packs and a pack's review. The page's loading, its windows and its clicks are in
// `browser/fake-settings.spec.ts` and `browser/settings.spec.ts`, which run the page.

const noop = () => {}
const text = (html: string) => html.replace(/<[^>]*>/g, ' ').replace(/&#x27;/g, "'").replace(/\s+/g, ' ')
const count = (html: string, part: string) => html.split(part).length - 1

describe('the General tab', () => {
  const html = renderToString(<GeneralTab listing={mockListing()} />)

  test('is one table: Setting, Value in use, Set in', () => {
    expect(count(html, '<table')).toBe(1)
    expect(text(html)).toMatch(/Setting\s+Value in use\s+Set in/)
  })

  test('names each setting with its key beneath', () => {
    expect(text(html)).toContain('Spend cap for one Ask ask.budget_usd')
    expect(text(html)).toContain('Free disk space to keep disk.floor_gib')
  })

  test('badges each row with its layer', () => {
    expect(text(html)).toMatch(/Time limit for one Ask.*120 s.*You/)
    expect(text(html)).toMatch(/Spend cap for one Ask.*\$0\.25.*This repo/)
    expect(text(html)).toMatch(/Free disk space to keep.*5 GiB.*Default/)
  })

  test('strikes out the value the repo overrode, and says whose it was', () => {
    expect(html).toMatch(/<s[^>]*>\$0\.50<\/s>/)
    expect(text(html)).toContain('yours, overridden by this repo')
    expect(count(html, '<s ')).toBe(1)
  })

  test('says nothing of a pack beating the user\'s value', () => {
    expect(text(html)).not.toContain('yours wins over')
  })

  test('shows no secret in the table', () => {
    expect(text(html)).not.toContain('notify.webhook')
  })

  test('lists the files the daemon reports, and none of its own', () => {
    expect(html).toContain('/home/mock/.config/collide/config.yaml')
    expect(html).toContain('/work/alpha/.collide/config.yaml')
    expect(text(html)).toMatch(/boards\/b-alpha\/config\.yaml \(no file yet\)/)
    expect(html).not.toContain('Application Support')
  })
})

describe('problems in place', () => {
  const { listing_ } = settingsProblemsWorld()
  const html = renderToString(<GeneralTab listing={listing_} />)

  test('show on the row of their setting, in the daemon\'s words', () => {
    const words = "`ask.timeout_s` in the user's config must be at least 10"
    expect(text(html)).toContain(`Time limit for one Ask ask.timeout_s 120 s ${words}`)
  })

  test('show above the table when they name no row', () => {
    expect(html).toMatch(/aria-label="Problems with the settings"/)
    expect(text(html)).toContain("is a name Collide's own settings use")
  })

  test('are absent when there are none', () => {
    expect(renderToString(<GeneralTab listing={mockListing()} />)).not.toContain('Problems with the settings')
  })
})

describe('the Secrets tab', () => {
  test('lists each secret as Set or Not set, with Set… or Replace…', () => {
    const html = renderToString(<SecretsTab listing={mockListing()} onSet={noop} />)
    expect(text(html)).toMatch(/webhook notify asks for it Not set/)
    expect(text(html)).toMatch(/apiKey gateway asks for it Set/)
    expect(html).toContain('aria-label="Set webhook"')
    expect(html).toContain('aria-label="Replace apiKey"')
  })

  test('shows no value, even one the answer should not have held', () => {
    const listing = mockListing()
    listing.entries = listing.entries.map((entry) =>
      entry.secret ? { ...entry, value: 'not-a-real-secret-0193' } : entry,
    )
    const html = renderToString(<SecretsTab listing={listing} onSet={noop} />)
    expect(html).not.toContain('not-a-real-secret-0193')
  })

  test('says so when no pack asks for a secret', () => {
    const html = renderToString(<SecretsTab listing={{ entries: [] }} onSet={noop} />)
    expect(text(html)).toContain('No pack of this board asks for a secret.')
  })
})

describe('the Packs tab', () => {
  const packs = [
    pack('collide/plan', 'builtin', 'builtin'),
    pack('demo/tracker', 'repo:.collide/packs/tracker', 'repo'),
    pack('tidy', 'dev:/work/tools/tidy', 'user', { enabled: false }),
  ]
  const html = renderToString(<PacksTab packs={packs} sources={[PLAN, TRACKER]} onAdd={noop} />)

  test('lists each pack with where it is from and its source', () => {
    expect(text(html)).toContain('collide/plan Built in')
    expect(text(html)).toContain('demo/tracker Brought by this repo · repo:.collide/packs/tracker')
    expect(text(html)).toContain('tidy Added by you · dev:/work/tools/tidy')
  })

  test('gives each pack its status count', () => {
    expect(count(html, `${PLAN.statuses.length} statuses`)).toBeGreaterThanOrEqual(1)
    expect(text(html)).toMatch(new RegExp(`demo/tracker.*${TRACKER.statuses.length} statuses`))
  })

  test('marks a pack that is off, and offers Add a pack…', () => {
    expect(text(html)).toMatch(/tidy.*Off/)
    expect(text(html)).toContain('Add a pack…')
  })
})

describe('a pack\'s review', () => {
  const added = reviewed('tidy', 'dev:/work/tools/tidy')
  const html = renderToString(<PackReview source={added.source} dev={added.dev} review={added.review!} />)

  test('says where it is from, what it runs and what it needs', () => {
    expect(text(html)).toContain('tidy is a pack. A pack runs code on this Mac')
    expect(text(html)).toContain('From: dev:/work/tools/tidy')
    expect(text(html)).toContain('hook on_start : hooks/start.mjs')
    expect(text(html)).toContain('provider tasks : providers/tasks.mjs')
    expect(text(html)).toContain('It needs: git')
  })

  test('lists its hosts under the words, and a pack with none shows no such line', () => {
    const hosted = { ...added.review!, hosts: ['registry.npmjs.org'] }
    const shown = text(renderToString(<PackReview source={added.source} dev={added.dev} review={hosted} />))
    expect(shown).toContain('Runs may reach these hosts without asking: registry.npmjs.org')
    expect(text(html)).not.toContain('hosts')
  })

  test('names the tree it is trusted at', () => {
    expect(text(html)).toContain('tree 0123456789ab')
  })

  // 0.9: a `dev:` pack is trusted per folder, so a change to it does not ask again.
  test('says a folder being developed is trusted as a folder and its changes do not ask again', () => {
    expect(text(html)).toContain('trusted as a folder')
    expect(text(html)).toContain('A change to it does not ask again')
    expect(text(html)).not.toContain('A change to it asks again')
  })

  test('says a pinned pack asks again when it changes', () => {
    const pinned = reviewed('tidy', 'git:/work/tools/tidy//pack@main')
    const shown = text(renderToString(<PackReview source={pinned.source} dev={pinned.dev} review={pinned.review!} />))
    expect(shown).toContain('A change to it asks again')
    expect(shown).not.toContain('trusted as a folder')
  })
})

describe('the tab the page opens on (ts-0286-mn)', () => {
  // The page reads in effects, which a render to a string does not run: the tabs are what shows.
  const owner = { rpc: () => new Promise(() => {}) } as unknown as OwnerClient
  const page = (initialTab?: SettingsTabId) =>
    renderToString(
      <SettingsPage
        owner={owner}
        boardId="b-alpha"
        boardName="alpha"
        sources={[]}
        onBack={noop}
        initialTab={initialTab}
        loadingDelayMs={0}
      />,
    )
  const selected = (html: string) => [...html.matchAll(/<button[^>]*role="tab"[^>]*aria-selected="true"[^>]*>(\w+)</g)]

  test('is General with no request', () => {
    expect(selected(page()).map((hit) => hit[1])).toEqual(['General'])
  })

  test('is the tab a request names', () => {
    expect(selected(page('agents')).map((hit) => hit[1])).toEqual(['Agents'])
    expect(selected(page('secrets')).map((hit) => hit[1])).toEqual(['Secrets'])
  })

  test('shows the page of that tab, and only that one', () => {
    // The reads have not answered: General draws its loading bars (no delay here), the Agents tab draws its own.
    expect(text(page('agents'))).not.toContain('Loading the settings')
    expect(text(page())).toContain('Loading the settings')
  })
})

describe('the title band of the page (ts-0306-ea)', () => {
  const owner = { rpc: () => new Promise(() => {}) } as unknown as OwnerClient
  const page = (props: { boardId: string | null; boardName: string | null; onBack?: () => void }) =>
    renderToString(<SettingsPage owner={owner} sources={[]} onBack={noop} {...props} />)
  const open = () => page({ boardId: 'b-alpha', boardName: 'alpha' })

  test('names the page Settings in a band, with the board in its scope', () => {
    const html = open()
    expect(html).toMatch(/<header[^>]*>.*<h1[^>]*>Settings<\/h1>/)
    expect(text(html)).toContain('Settings Choices for alpha and for you')
  })

  test('has one heading', () => {
    expect(count(open(), '<h1')).toBe(1)
  })

  test('draws no "for <board>" line in the card', () => {
    expect(open()).not.toContain('>for alpha<')
  })

  test('has Back to the board in the band, and not in the card', () => {
    const html = open()
    expect(html).toContain('<header')
    expect(html.slice(0, html.indexOf('</header>'))).toContain('Back to the board')
    expect(count(html, 'Back to the board')).toBe(1)
  })

  test('still draws the band when no board is open', () => {
    const html = page({ boardId: null, boardName: null })
    expect(html).toMatch(/<h1[^>]*>Settings<\/h1>/)
    expect(text(html)).toContain('Choices for this board and for you')
    expect(html).toContain('Back to the board')
    expect(text(html)).toContain('Open a board to see its settings.')
  })

  test('keeps the Settings label on the card', () => {
    expect(open()).toContain('aria-label="Settings"')
  })
})

// The Settings lists as lists (ts-0310-dt; note 106): a read that failed is the error state with Retry, the secrets'
// empty list says when it fills.
describe('the Settings reads', () => {
  test('a read that failed names what could not be read, gives the reason, and Retry reads again', async () => {
    const { Reading } = await import('../src/settings/SettingsPage.tsx')
    let retried = 0
    const html = renderToString(
      <Reading
        what={{ state: 'failed', message: 'the daemon did not answer' }}
        name="the packs"
        retry={async () => {
          retried += 1
        }}
      >
        {() => null}
      </Reading>,
    )
    expect(html).toContain('role="alert"')
    expect(html).toContain('The packs could not be read.')
    expect(html).toContain('the daemon did not answer')
    expect(html).toMatch(/<button[^>]*>Retry<\/button>/)
    expect(retried).toBe(0)
  })

  test('the secrets list with none says when one shows', () => {
    const html = renderToString(<SecretsTab listing={{ entries: [] }} onSet={noop} />)
    expect(html).toContain('<b class="font-semibold">No pack of this board asks for a secret.</b>')
    expect(html).toContain('A secret shows here when a pack of this board asks for one.')
  })

  test('the General tab shows questions.keep fallback notices', () => {
    const listing = mockListing()
    listing.notices = [
      '`questions.keep.plain` is set to `notes`, but source `plain` has no `comment` or `addNote` op; keeping questions local.',
    ]
    const html = renderToString(<GeneralTab listing={listing} />)
    expect(html).toContain('aria-label="Settings notices"')
    expect(text(html)).toContain('keeping questions local.')
  })
})
