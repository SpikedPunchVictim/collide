import { isValidElement, type ReactElement, type ReactNode } from 'react'
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { HostCard } from '../src/loop/HostCard.tsx'
import { Queue, type QueueActions } from '../src/loop/Queue.tsx'
import type { QueueItem } from '../src/loop/types.ts'
import { hostSettingsBoard } from '../src/overview/model.ts'
import type { OwnerClient } from '../src/owner/index.ts'
import { HostsPanel } from '../src/settings/HostsTab.tsx'
import { SettingsPage } from '../src/settings/SettingsPage.tsx'
import {
  COMMENT_RULE_WORDS,
  HOSTS_EXPLANATION,
  type HostsData,
  askedHostRows,
  checkHostName,
  hostProblem,
  hostRows,
  isGitHost,
} from '../src/settings/hosts-model.ts'
import { hostItem } from './support/loop-world.ts'
import { SettingsWorld } from './support/settings-world.ts'

const NOW = Date.parse('2026-12-30T10:00:00Z')
const text = (html: string) => html.replace(/<[^>]*>/g, ' ').replace(/&#x27;/g, "'").replace(/\s+/g, ' ')
const ok = async () => null

function sampleData(over: Partial<HostsData> = {}): HostsData {
  return {
    files: [
      {
        scope: 'global',
        path: '/home/mock/.config/collide/config.yaml',
        exists: true,
        has_comment: false,
        hosts: ['crates.io'],
      },
      {
        scope: 'board',
        path: '/home/mock/.config/collide/boards/b-alpha/config.yaml',
        exists: true,
        has_comment: false,
        hosts: ['registry.npmjs.org'],
      },
    ],
    git_hosts: ['git.corp.example'],
    asked: [],
    ...over,
  }
}

describe('hosts-model validation', () => {
  test('accepts plain host names and refuses schemes, wildcards, paths, ports and bad labels', () => {
    expect(checkHostName('registry.npmjs.org')).toBeNull()
    expect(checkHostName('  Crates.IO  ')).toBeNull()
    expect(checkHostName('')).toContain('Enter a host name')
    expect(checkHostName('https://example.com')).toContain('scheme')
    expect(checkHostName('*.example.com')).toContain('wildcard')
    expect(checkHostName('example.com/pkg')).toContain('path')
    expect(checkHostName('example.com:443')).toContain('port')
    expect(checkHostName('not a host')).toContain('not a host name')
    expect(checkHostName('-bad.example')).toContain('not a host name')
  })

  test('identifies built-in git hosts, subdomains and remote git hosts', () => {
    expect(isGitHost('github.com')).toBe(true)
    expect(isGitHost('api.github.com')).toBe(true)
    expect(isGitHost('gitlab.com')).toBe(true)
    expect(isGitHost('git.corp.example', ['git.corp.example'])).toBe(true)
    expect(isGitHost('sub.git.corp.example', ['git.corp.example'])).toBe(true)
    expect(isGitHost('notgithub.com')).toBe(false)
    expect(hostProblem('github.com')).toContain('serves git')
    expect(hostProblem('git.corp.example', ['git.corp.example'])).toContain('serves git')
    expect(hostProblem('registry.npmjs.org', ['git.corp.example'])).toBeNull()
  })

  test('flattens hosts from both files and hides already-listed asked hosts', () => {
    const data = sampleData({
      asked: [
        { host: 'crates.io', last_asked_ms: NOW - 1000, run: 'r-1', task: 'ts-1', answer: 'allowed_run', git: false },
        { host: 'pypi.org', last_asked_ms: NOW - 2000, run: 'r-2', task: 'ts-2', answer: 'denied', git: false },
      ],
    })
    expect(hostRows(data).map((row) => `${row.host}:${row.scope}`)).toEqual([
      'crates.io:global',
      'registry.npmjs.org:board',
    ])
    expect(askedHostRows(data, NOW).map((row) => row.host)).toEqual(['pypi.org'])
  })
})

describe('HostsPanel view', () => {
  test('lists hosts from both files with where each applies and states the rule', () => {
    const html = renderToString(
      <HostsPanel data={sampleData()} nowMs={NOW} busy={false} refusal={null} notice={null} onAdd={ok} onRemove={ok} />,
    )
    const plain = text(html)
    expect(plain).toContain(HOSTS_EXPLANATION)
    expect(plain).toContain('run.hosts')
    expect(plain).toContain('crates.io')
    expect(plain).toContain('Every board')
    expect(plain).toContain('registry.npmjs.org')
    expect(plain).toContain('This board')
    expect(html).toContain('aria-label="Remove crates.io (Every board)"')
    expect(html).toContain('aria-label="Remove registry.npmjs.org (This board)"')
    expect(plain).toContain(COMMENT_RULE_WORDS)
    expect(plain).toContain('/home/mock/.config/collide/config.yaml')
    expect(plain).toContain('/home/mock/.config/collide/boards/b-alpha/config.yaml')
  })

  test('shows an empty list state when neither file sets a host', () => {
    const empty = sampleData({
      files: [
        { scope: 'global', path: '/g/config.yaml', exists: false, has_comment: false, hosts: [] },
        { scope: 'board', path: '/b/config.yaml', exists: false, has_comment: false, hosts: [] },
      ],
    })
    const html = renderToString(
      <HostsPanel data={empty} nowMs={NOW} busy={false} refusal={null} notice={null} onAdd={ok} onRemove={ok} />,
    )
    expect(text(html)).toContain('No hosts are listed yet.')
  })

  test('warns prominently with the file path when a file has a comment', () => {
    const commented = sampleData({
      files: [
        { scope: 'global', path: '/home/mock/.config/collide/config.yaml', exists: true, has_comment: true, hosts: [] },
        { scope: 'board', path: '/home/mock/.config/collide/boards/b-alpha/config.yaml', exists: false, has_comment: false, hosts: [] },
      ],
    })
    const html = renderToString(
      <HostsPanel data={commented} nowMs={NOW} busy={false} refusal={null} notice={null} onAdd={ok} onRemove={ok} />,
    )
    expect(html).toContain('role="note"')
    expect(text(html)).toContain(COMMENT_RULE_WORDS)
    expect(text(html)).toContain('/home/mock/.config/collide/config.yaml has a comment.')
  })

  test('shows refusal and notice messages', () => {
    const refused = renderToString(
      <HostsPanel
        data={sampleData()}
        nowMs={NOW}
        busy={false}
        refusal="github.com serves git, so it cannot be added to run.hosts"
        notice={null}
        onAdd={ok}
        onRemove={ok}
      />,
    )
    expect(refused).toContain('role="alert"')
    expect(text(refused)).toContain('github.com serves git')

    const added = renderToString(
      <HostsPanel
        data={sampleData()}
        nowMs={NOW}
        busy={false}
        refusal={null}
        notice="Added pypi.org for this board. It holds from the next phase on."
        onAdd={ok}
        onRemove={ok}
      />,
    )
    expect(added).toContain('role="status"')
    expect(text(added)).toContain('Added pypi.org for this board.')
  })

  test('Sites runs have asked for shows allowed, denied and git hosts, and hides hosts already on the list', () => {
    const data = sampleData({
      asked: [
        {
          host: 'registry.npmjs.org',
          last_asked_ms: NOW - 1000,
          run: 'r-0',
          task: 'ts-0001-aa',
          answer: 'allowed_run',
          git: false,
        },
        {
          host: 'pypi.org',
          last_asked_ms: NOW - 60_000,
          run: 'r-1',
          task: 'ts-0100-ab',
          answer: 'allowed_phase',
          git: false,
        },
        {
          host: 'cdn.example.test',
          last_asked_ms: NOW - 120_000,
          run: 'r-2',
          task: 'ts-0200-cd',
          answer: 'denied',
          git: false,
        },
        {
          host: 'github.com',
          last_asked_ms: NOW - 180_000,
          run: 'r-3',
          task: 'ts-0300-ef',
          answer: 'allowed_phase',
          git: true,
        },
      ],
    })
    const html = renderToString(
      <HostsPanel data={data} nowMs={NOW} busy={false} refusal={null} notice={null} onAdd={ok} onRemove={ok} />,
    )
    const plain = text(html)
    expect(plain).toContain('Sites runs have asked for')
    // Already listed on `run.hosts` -> must not appear in the asked-for table.
    const askedSection = html.slice(html.indexOf('Sites runs have asked for'))
    const askedPlain = text(askedSection)
    expect(askedPlain).not.toContain('registry.npmjs.org')
    expect(askedPlain).not.toContain('ts-0001-aa')

    // Allowed (not on list): shown with one-press Add button.
    expect(askedPlain).toContain('pypi.org')
    expect(askedPlain).toContain('ts-0100-ab')
    expect(askedPlain).toContain('Allowed for the phase')
    expect(askedSection).toContain('aria-label="Add pypi.org"')

    // Denied: shown too so the person can change their mind.
    expect(askedPlain).toContain('cdn.example.test')
    expect(askedPlain).toContain('ts-0200-cd')
    expect(askedPlain).toContain('Denied')
    expect(askedSection).toContain('aria-label="Add cdn.example.test"')

    // Git host: shown with reason it cannot be added, and NO Add button.
    expect(askedPlain).toContain('github.com')
    expect(askedPlain).toContain('ts-0300-ef')
    expect(askedPlain).toContain('github.com serves git')
    expect(askedSection).not.toContain('aria-label="Add github.com"')
  })
})

describe('SettingsWorld config.hosts and config.set integration', () => {
  test('adds and removes hosts via config.set and updates config.hosts', async () => {
    const world = new SettingsWorld()
    world.hosts = sampleData({
      asked: [
        { host: 'pypi.org', last_asked_ms: NOW, run: 'r-1', task: 'ts-1', answer: 'denied', git: false },
      ],
    })
    await world.owner.rpc('config.set', {
      board: 'b-alpha',
      key: 'run.hosts',
      value: ['pypi.org', 'registry.npmjs.org'],
      layer: 'user',
      secret: false,
    })
    const afterAdd = await world.owner.rpc('config.hosts', { board: 'b-alpha' })
    expect(afterAdd.files.find((f) => f.scope === 'board')?.hosts).toEqual(['pypi.org', 'registry.npmjs.org'])
    expect(afterAdd.asked).toEqual([])

    await world.owner.rpc('config.set', {
      board: 'b-alpha',
      key: 'run.hosts',
      value: ['registry.npmjs.org'],
      layer: 'user',
      secret: false,
    })
    const afterRemove = await world.owner.rpc('config.hosts', { board: 'b-alpha' })
    expect(afterRemove.files.find((f) => f.scope === 'board')?.hosts).toEqual(['registry.npmjs.org'])
    expect(afterRemove.asked.map((each) => each.host)).toEqual(['pypi.org'])
  })
})

describe('HostCard links to Settings without adding always allow', () => {
  test('keeps only run/phase allow and deny, and shows the Settings link when provided', () => {
    const item = hostItem('q-1', 'r-1', 'scratch:1', 'registry.example.test')
    const noopAsync = async () => {}
    const html = renderToString(
      <HostCard
        item={item}
        sending={false}
        actions={{ allowHostForRun: noopAsync, allowHostForPhase: noopAsync, denyHost: noopAsync }}
        onOpenHosts={() => {}}
      />,
    )
    const plain = text(html)
    expect(plain).toContain('Allow for this run')
    expect(plain).toContain('Deny the host')
    expect(plain).not.toContain('Always allow')
    expect(plain).toContain('Allow hosts for every run in Settings…')
  })

  test('resolves the host card run board instead of the active board and opens Hosts settings for that board', () => {
    const runs = [
      { id: 'r-alpha', board: 'b-alpha' },
      { id: 'r-beta', board: 'b-beta' },
      { id: 'r-noboard', board: null },
    ]
    const betaItem = hostItem('q-beta', 'r-beta', 'scratch:1', 'registry.example.test')
    const missingItem = hostItem('q-missing', 'r-missing', 'scratch:1', 'registry.example.test')
    const noBoardItem = hostItem('q-noboard', 'r-noboard', 'scratch:1', 'registry.example.test')
    const looseItem: QueueItem = { ...betaItem, id: 'q-loose', run: null }

    expect(hostSettingsBoard(runs, betaItem, 'b-alpha')).toBe('b-beta')
    expect(hostSettingsBoard(runs, missingItem, 'b-alpha')).toBe('b-alpha')
    expect(hostSettingsBoard(runs, noBoardItem, 'b-alpha')).toBe('b-alpha')
    expect(hostSettingsBoard(runs, looseItem, 'b-alpha')).toBe('b-alpha')

    const noopAsync = async () => {}
    const queueActions = {
      allowOnce: noopAsync,
      deny: noopAsync,
      accept: noopAsync,
      acceptLeavingPrivate: noopAsync,
      keepAndAccept: noopAsync,
      cancelAccept: () => {},
      keepFollowUp: noopAsync,
      dismiss: noopAsync,
      reprompt: noopAsync,
      discard: noopAsync,
      keep: () => {},
      pickFile: noopAsync,
      openItem: noopAsync,
      dismissRefusal: () => {},
      allowHostForRun: noopAsync,
      allowHostForPhase: noopAsync,
      denyHost: noopAsync,
      retry: noopAsync,
      dismissSourceCheck: noopAsync,
      dismissStatusCheck: noopAsync,
      answerSourceCheck: noopAsync,
      answerStatusCheck: noopAsync,
    } as unknown as QueueActions

    const opened: (string | null)[] = []
    const queueTree = Queue({
      open: betaItem,
      others: [],
      diff: null,
      diffProblem: null,
      followUps: [],
      followUpsProblem: null,
      askingAccept: false,
      picked: null,
      patch: null,
      sending: false,
      hostRefusal: null,
      onOpenHosts: (item) => opened.push(hostSettingsBoard(runs, item, 'b-alpha')),
      sourceFacts: {},
      confirmingDiscard: false,
      budget: { usd: 6 },
      record: null,
      actions: queueActions,
      listState: { kind: 'read' },
    })

    // Expand function components along the rendered Queue -> QueueRows -> Item -> HostCard path and click the link.
    const findLink = (node: ReactNode): (() => void) | null => {
      if (node == null || typeof node !== 'object') return null
      if (Array.isArray(node)) {
        for (const child of node) {
          const hit = findLink(child)
          if (hit !== null) return hit
        }
        return null
      }
      if (!isValidElement(node)) return null
      const el = node as ReactElement<Record<string, unknown>>
      if (el.props.children === 'Allow hosts for every run in Settings…' && typeof el.props.onClick === 'function') {
        return el.props.onClick as () => void
      }
      if (typeof el.type === 'function') {
        const rendered = (el.type as (props: Record<string, unknown>) => ReactNode)(el.props)
        const hit = findLink(rendered)
        if (hit !== null) return hit
      }
      return findLink(el.props.children as ReactNode)
    }

    const click = findLink(queueTree)
    expect(click).not.toBeNull()
    click!()
    expect(opened).toEqual(['b-beta'])

    const owner = { rpc: () => new Promise(() => {}) } as unknown as OwnerClient
    const settingsHtml = renderToString(
      <SettingsPage
        owner={owner}
        boardId={opened[0]!}
        boardName="beta"
        initialTab="hosts"
        sources={[]}
        onBack={() => {}}
      />,
    )
    expect(text(settingsHtml)).toContain('Choices for beta and for you')
    expect(settingsHtml).toMatch(/aria-selected="true"[^>]*>Hosts</)
  })
})
