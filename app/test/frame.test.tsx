import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { BoardMenuBody } from '../src/frame/BoardMenu.tsx'
import { Frame, type FrameProps } from '../src/frame/Frame.tsx'
import { actionForKey, tabOfAction } from '../src/frame/actions.ts'
import { TABS, type TabId, isTyping } from '../src/frame/tabs.ts'
import { missingBoard } from './support/loop-world.ts'
import { twoBoards } from './support/worlds.ts'

// The frame (ts-0179-ke) is a function of its props, so it renders for any state with no browser. Clicks, keys and the
// menu's popover need Chrome: `browser/fake-shell.spec.ts` drives them over the same worlds.

const noop = () => {}

async function frameProps(over: Partial<FrameProps> = {}): Promise<FrameProps> {
  const { boards } = await twoBoards().owner.rpc('board.list')
  return {
    tab: 'tasks',
    onTab: noop,
    settingsOpen: false,
    onSettingsOpen: noop,
    boards,
    boardId: boards[0]!.id,
    folderProblems: [],
    onChooseBoard: noop,
    onOpenFolder: async () => {},
    tasks: <p>the tasks page</p>,
    planning: <p>the planning page</p>,
    comms: <p>the Comms page</p>,
    overview: <p>the overview page</p>,
    settings: () => <p>the settings page</p>,
    ...over,
  }
}

async function show(over: Partial<FrameProps> = {}): Promise<string> {
  return renderToString(<Frame {...await frameProps(over)} />)
}

describe('the four tabs', () => {
  test('are named in order, each with its subtitle', async () => {
    const html = await show()
    const escaped = (words: string) => words.replaceAll("'", '&#x27;')
    const places = TABS.flatMap((tab) => [
      html.indexOf(`>${tab.name}</span>`),
      html.indexOf(`>${escaped(tab.subtitle)}</span>`),
    ])
    expect(places).toHaveLength(8)
    expect(places.every((place) => place >= 0)).toBe(true)
    expect(places).toEqual([...places].sort((a, b) => a - b))
  })

  test('are the four of the window, in the order of the keys', () => {
    expect(TABS.map((tab) => tab.name)).toEqual(['Tasks', 'Planning', 'Comms', 'Events'])
    expect(TABS.map((tab) => tab.subtitle)).toEqual([
      'the whole board',
      'what to build next',
      'sessions with an agent',
      'what happened',
    ])
  })

  test('mark only the shown one as selected', async () => {
    const html = await show({ tab: 'planning' })
    expect(html.match(/aria-selected="true"/g)).toHaveLength(1)
    expect(html).toMatch(/aria-selected="true"[^>]*><span[^>]*>Planning/)
  })
})

describe('keys', () => {
  test.each([
    ['0', 'overview'],
    ['1', 'tasks'],
    // The keys of the tabs the Overview took over still lead to what they showed.
    ['2', 'overview'],
    ['3', 'overview'],
    ['4', 'planning'],
    ['5', 'comms'],
    ['6', 'events'],
  ] as const)('%s shows %s', (key, tab) => {
    expect(tabOfAction(actionForKey(key, 'window'))).toBe(tab)
  })

  test.each(['7', '12', 'a', '/', 'Enter', ''])('%j shows no tab', (key) => {
    expect(tabOfAction(actionForKey(key, 'window'))).toBeNull()
  })

  test.each([
    { tagName: 'INPUT' },
    { tagName: 'TEXTAREA' },
    { tagName: 'SELECT' },
    { tagName: 'DIV', isContentEditable: true },
  ])('a text box does not take them: %j', (target) => {
    expect(isTyping(target)).toBe(true)
  })

  test.each([null, { tagName: 'BUTTON' }, { tagName: 'BODY' }, { tagName: 'DIV', isContentEditable: false }])(
    'anything else lets them through: %j',
    (target) => {
      expect(isTyping(target)).toBe(false)
    },
  )
})

describe('the top bar', () => {
  test('the board menu button names the board and its default line', async () => {
    const html = await show()
    expect(html).toContain('alpha')
    expect(html).toContain('· main')
  })

  test('says Boards when no board is open', async () => {
    const html = await show({ boards: [], boardId: null })
    expect(html).toContain('>Boards<')
  })

  test('has a Settings button and no Desk or autopilot control', async () => {
    const html = await show()
    expect(html).toContain('Settings')
    expect(html).not.toContain('Desk')
    expect(html).not.toContain('utopilot')
  })

  test('has an empty place for the view picker, which a picker fills', async () => {
    expect(await show()).not.toContain('the view picker')
    expect(await show({ viewPicker: <b>the view picker</b> })).toContain('the view picker')
  })
})

describe('Settings (ts-0241-so)', () => {
  // Whether Settings is open is the window's to say, so a board opened from the menu can close it.
  const selected = (html: string) => html.includes('aria-selected="true"')

  test('shows the page of the tab while the window says it is closed', async () => {
    const html = await show({ settingsOpen: false })
    expect(html).toContain('the tasks page')
    expect(html).not.toContain('the settings page')
    expect(selected(html)).toBe(true)
  })

  test('shows the Settings page and no tab while the window says it is open', async () => {
    const html = await show({ settingsOpen: true })
    expect(html).toContain('the settings page')
    expect(html).not.toContain('the tasks page')
    expect(selected(html)).toBe(false)
  })

  test('marks the Settings button pressed while it is open', async () => {
    expect(await show({ settingsOpen: true })).toContain('aria-pressed="true"')
    expect(await show({ settingsOpen: false })).not.toContain('aria-pressed="true"')
  })
})

describe('the board menu lists', () => {
  const body = async (over: Partial<Parameters<typeof BoardMenuBody>[0]> = {}) => {
    const { boards } = await twoBoards().owner.rpc('board.list')
    return renderToString(
      <BoardMenuBody
        boards={boards}
        boardId="b-beta"
        problems={[]}
        onChoose={noop}
        onOpenFolder={async () => {}}
        {...over}
      />,
    )
  }

  test('every board with its default line and its folder', async () => {
    const html = await body()
    expect(html).toContain('alpha')
    expect(html).toContain('beta')
    expect(html).toContain('/work/alpha')
    expect(html).toContain('/work/beta')
    expect(html).toMatch(/line <b>main<\/b>/)
    expect(html).toMatch(/line <b>develop<\/b>/)
  })

  test('Remove from Collide… for the board in use, when the page can remove it', async () => {
    const html = await body({ onRemove: noop })
    expect(html).toContain('Remove from Collide…')
  })

  test('no Remove from Collide… without a board in use', async () => {
    expect(await body({ onRemove: noop, boardId: null })).not.toContain('Remove from Collide…')
    expect(await body()).not.toContain('Remove from Collide…')
  })

  test('the board in use as current', async () => {
    const html = await body()
    expect(html.match(/aria-current="true"/g)).toHaveLength(1)
    expect(html).toMatch(/aria-current="true"[^>]*>(?:(?!<\/button>)[^])*beta/)
  })

  test('a way to open a folder by its typed path', async () => {
    const html = await body()
    expect(html).toContain('Open a folder…')
    expect(html).toContain('aria-label="Folder path"')
  })

  test('a folder that could not be opened says why', async () => {
    expect(await body({ problems: ['This folder is not a git repository.'] })).toContain(
      'This folder is not a git repository.',
    )
  })

  test('why a folder was not opened', async () => {
    const html = await body({ problems: ['This folder is not a git repository.'] })
    expect(html).toContain('This folder is not a git repository.')
  })

  test('a board whose folder is gone, saying "folder not found" in its row and no other row', async () => {
    const { boards } = await twoBoards().owner.rpc('board.list')
    const html = await body({ boards: [boards[0]!, missingBoard('b-gone', '/work/gone')] })
    expect(html.match(/folder not found/g)).toHaveLength(1)
    expect(html).toMatch(/folder not found · <\/span>(?:(?!<\/button>)[^])*\/work\/gone/)
  })

  test('no folder picker where the page has none', async () => {
    expect(await body()).not.toContain('Choose a folder…')
    expect(await body({ pickFolder: null })).not.toContain('Choose a folder…')
  })

  test('a folder picker in the shell, beside the typed path', async () => {
    const html = await body({ pickFolder: async () => null })
    expect(html).toContain('Choose a folder…')
    expect(html).toContain('aria-label="Folder path"')
  })
})

describe('what each tab shows', () => {
  const shown = async (tab: TabId) => show({ tab })

  test('Tasks, Planning, Comms and the Overview show the pages they are given', async () => {
    expect(await shown('tasks')).toContain('the tasks page')
    expect(await shown('planning')).toContain('the planning page')
    expect(await shown('comms')).toContain('the Comms page')
    expect(await shown('overview')).toContain('the overview page')
  })

  test('the dock is at the foot of every page but Comms, which shows the same session', async () => {
    const dock = <p>the dock</p>
    for (const tab of ['tasks', 'planning', 'overview'] as const) {
      expect(await show({ tab, dock })).toContain('the dock')
    }
    expect(await show({ tab: 'comms', dock })).not.toContain('the dock')
    expect(await show({ tab: 'comms', dock, settingsOpen: true })).toContain('the dock')
  })
})
