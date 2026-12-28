import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { loadTasks } from '../src/tasks/load.ts'
import { PlanningView, type PlanningViewProps } from '../src/planning/PlanningView.tsx'
import { planningWorld } from './support/planning-world.ts'

// The Planning tab drawn to text over the scripted world (ts-0195-ju). What a click does is in
// `browser/fake-planning.spec.ts`, and the counts against the real CLI are in `browser/planning.spec.ts`.

const noop = () => {}

async function page(over: Partial<PlanningViewProps> = {}): Promise<string> {
  const world = planningWorld()
  const data = await loadTasks(world.owner, 'b-alpha', null)
  const sections = await world.owner.rpc('task.sections', { board: 'b-alpha' })
  return renderToString(
    <PlanningView data={data} sections={sections} picked={null} onPick={noop} onOpenTask={noop} {...over} />,
  )
}

/** The text of the part of the page under the heading `name`, up to the next heading of its level. */
function under(html: string, name: string): string {
  const from = html.indexOf(`>${name}<`)
  expect(from, `a heading "${name}"`).toBeGreaterThan(-1)
  const rest = html.slice(from + 1)
  const next = rest.search(/<h2/)
  return (next === -1 ? rest : rest.slice(0, next)).replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ')
}

describe('the head of the page', () => {
  test('says Planning, and that a session writes the proposal', async () => {
    const html = await page()
    expect(html).toContain('>Planning<')
    expect(html).toContain('A planning session writes the proposal beside its chat.')
    expect(html).not.toMatch(/Stage\s+\d/)
  })

  test('offers Plan… on each epic only when the page can start one', async () => {
    expect(await page()).not.toContain('>Plan…</button>')
    const html = await page({ onPlan: noop })
    expect(html.match(/>Plan…<\/button>/g)).toHaveLength(2)
  })

  test('has no Sort and no merge', async () => {
    const words = (await page()).replace(/<[^>]+>/g, ' ')
    expect(words).not.toMatch(/\b(Sort|Merge)\b/i)
  })
})

describe('the epics', () => {
  test('are a tile for each, with how many are done of how many, and the next ready task', async () => {
    const words = under(await page(), 'Epics')
    expect(words).toContain('Board UI first 1 of 5 done · next: Show each copy')
    expect(words).toContain('GitHub source 2 of 4 done · next: Read more issues')
  })
})

describe('the proposals', () => {
  test('are each with its state and its section and feature counts', async () => {
    const words = under(await page(), 'Proposals')
    expect(words).toContain('Board UI before GitHub draft · 3 sections, 4 features')
    expect(words).toContain('GitHub source accepted · 2 sections, 2 features')
  })

  test('say only on branch <branch> for the one that is only on a branch', async () => {
    const words = under(await page(), 'Proposals')
    expect(words).toContain('Loose ideas draft · 0 sections, 1 feature only on branch plan/ui-first')
    expect(words.match(/only on branch/g)).toHaveLength(1)
  })

  test('mark the one Readiness shows', async () => {
    const html = await page({ picked: 'plan:pr-0002-bb' })
    expect(html.match(/<button[^>]*aria-pressed="true"[^>]*data-proposal="plan:pr-0002-bb"/)).not.toBeNull()
    expect(html.match(/aria-pressed="true"/g)).toHaveLength(1)
  })
})

describe('the features by section', () => {
  test('are a row for each, under Section, Feature, From, State and Task', async () => {
    const html = await page()
    for (const name of ['Section', 'Feature', 'From', 'State', 'Task']) {
      expect(html).toMatch(new RegExp(`<th[^>]*>${name}</th>`))
    }
    expect(html.match(/data-feature="/g)).toHaveLength(7)
  })

  test('name the tasks by short id and the state each feature has come to', async () => {
    const words = under(await page(), 'Features by section')
    expect(words).toContain('Issues as tasks GitHub source 1 of 2 done 0005-ee 0007-gg')
    expect(words).toContain('Settings view GitHub source accepted')
  })

  test('say a near-duplicate looks like the other', async () => {
    const words = under(await page(), 'Features by section')
    expect(words).toContain('Setting looks like Settings')
    expect(words).toContain('Settings looks like Setting')
  })

  test('say Unsorted for a feature with no section', async () => {
    const html = await page()
    expect(html).toMatch(/data-section="Unsorted"/)
  })
})

describe('readiness', () => {
  test('is the picked proposal, with its checklist, disabled', async () => {
    const html = await page({ picked: 'plan:pr-0001-aa' })
    const words = under(html, 'Readiness')
    expect(words).toContain('Board UI before GitHub')
    expect(words).toContain('The Features part has no problems')
    expect(words).toContain('F2 has no task; ts-0004-dd has no feature')
    const part = html.slice(html.indexOf('>Readiness<'))
    const boxes = [...part.matchAll(/<input[^>]*>/g)].map((each) => each[0])
    expect(boxes).toHaveLength(5)
    expect(boxes.every((box) => box.includes('disabled'))).toBe(true)
  })

  test('is the first open proposal when none is picked', async () => {
    const words = under(await page(), 'Readiness')
    expect(words).toContain('Board UI before GitHub')
  })

  test('has a proposal to show only when the board has one', async () => {
    const world = planningWorld()
    world.listing = world.listing.filter((each) => each.kind !== 'proposal')
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const html = renderToString(
      <PlanningView data={data} sections={null} picked={null} onPick={noop} onOpenTask={noop} />,
    )
    expect(under(html, 'Readiness')).toContain('No proposal yet.')
    // The empty state says when it fills (ts-0311-nv; note 106).
    expect(under(html, 'Readiness')).toContain('A proposal shows here once one is written or shared.')
  })

  test('disables Accept the plan and names open items when readiness checks fail', async () => {
    const html = await page({ picked: 'plan:pr-0001-aa' })
    const words = under(html, 'Readiness')
    expect(words).toContain('Accept the plan')
    expect(words).toMatch(/open item(s)? left before accepting/)
  })

  test('renders What do you want to build prompt and gap filter checkbox', async () => {
    const html = await page()
    expect(html).toContain('What do you want to build?')
    expect(html).toContain('Start planning')
    expect(html).toContain('Show only parts with no task')
  })

  test('disables Accept the plan and names open questions when included questions remain open', async () => {
    const world = planningWorld()
    const base = await loadTasks(world.owner, 'b-alpha', null)
    const proposal = base.corpus.find((task) => task.key === 'plan:pr-0002-bb')!
    const openQ = {
      ...proposal,
      key: 'plan:qu-0009-zz',
      kind: 'question',
      title: 'Keep legacy API?',
      state: { status: 'open', category: 'ready' as const },
      links: [],
    }
    const data = {
      ...base,
      corpus: base.corpus
        .map((task) =>
          task.key === proposal.key ? { ...task, links: [...task.links, { type: 'includes', to: 'qu-0009-zz' }] } : task,
        )
        .concat(openQ),
    }
    const sections = await world.owner.rpc('task.sections', { board: 'b-alpha' })
    const html = renderToString(
      <PlanningView
        data={data}
        sections={sections}
        picked="plan:pr-0002-bb"
        onPick={noop}
        onOpenTask={noop}
        onAcceptProposal={noop}
      />,
    )
    const words = under(html, 'Readiness')
    expect(words).toContain('1 open question left before accepting.')
    expect(html).toMatch(/disabled[^>]*title="1 open question\(s\) left before accepting: qu-0009-zz"/)
  })
})
