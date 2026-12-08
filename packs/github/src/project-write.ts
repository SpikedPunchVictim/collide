// The write of a Projects item's Status field. GitHub has no conditional write, so the version check is a read of the
// item before the write: it catches an edit made before the caller asked, and not one that lands between the read and
// the mutation. The mutation's name and shapes (`updateProjectV2ItemFieldValue`, `singleSelectOptionId`) are inferred
// from GitHub's documentation, to be checked in the owner's live run (`ts-0302-kg`).
import type { ApplyResultInput, TaskInput } from '@collide/pack-sdk'
import { ApiError } from './api.ts'
import type { ApiClient } from './api.ts'
import { draftTask, heldTask, isDraft, readItem, splitVersion } from './project-items.ts'
import type { Made, ProjectItem } from './project-items.ts'
import { lacksProjectScope, projectAccess, projectName } from './projects.ts'
import type { ProjectFound } from './projects.ts'
import { sameRepo, taskOf } from './issues.ts'
import { NO_STATUS } from './statuses.ts'
import type { Mapping } from './statuses.ts'

/** What a write needs of its source: the repositories and projects it reads, as they are now. */
export interface ProjectEnv {
  api: ApiClient
  repos: string[]
  origin: string | null
  projects: ProjectFound[]
  statusField: string
  mapping: Mapping | null | undefined
  /** Records a task that a write produced, so that the next poll does not tell it again. */
  note(task: TaskInput, made?: Made): void
}

const MAX_SAID = 200

export const refuse = (message: string): ApplyResultInput => ({ outcome: 'refused', message })

/** GitHub's own words as one short line of plain text. */
export const plain = (said: string): string => {
  const line = said.replace(/[\u0000-\u001f\u007f-\u009f]+/g, ' ').trim()
  return line.length > MAX_SAID ? `${line.slice(0, MAX_SAID)}...` : line
}

/** The categories a `setStatus` may name: each is written as the first status the mapping lists for it. */
export const CATEGORIES = ['backlog', 'ready', 'active', 'review', 'done', 'dropped']

type Effect = Extract<ApplyResultInput, { outcome: 'ok' }>['items'][number]

export const effectOf = (from: TaskInput, to: TaskInput): Effect => ({
  key: to.key,
  version: to.version,
  from: { category: from.state.category, status: from.state.status },
  to: { category: to.state.category, status: to.state.status },
})

/** The task core holds of an item: a draft's, or the issue's with the project's option and the joined version. */
export function taskOfItem(env: ProjectEnv, item: ProjectItem): TaskInput {
  if (isDraft(item)) return draftTask(item, env.mapping)
  const repo = env.repos.find((name) => sameRepo(name, item.content.repo)) ?? item.content.repo
  return heldTask(taskOf(item.content.issue, repo, env.origin), item, env.mapping)
}

/** What a write made of an item, for the loop to hold: the item, and the issue's plain task when a repo is read. */
export function madeOf(env: ProjectEnv, item: ProjectItem): Made {
  if (isDraft(item)) return { item }
  const repo = env.repos.find((name) => sameRepo(name, item.content.repo))
  if (repo === undefined) return { item }
  return { item, plain: taskOf(item.content.issue, repo, env.origin) }
}

/** The option a status names in `project`: through the mapping for a category, else by its own name. */
function optionOf(
  env: ProjectEnv,
  project: ProjectFound,
  status: string,
): { id: string; name: string } | ApplyResultInput {
  const where = projectName(project)
  if (status === NO_STATUS) return refuse(`${NO_STATUS} is no option of ${where}: pick one of its Status options`)
  const { options } = project.field
  let name = status
  if (CATEGORIES.includes(status)) {
    const categories = env.mapping?.categories as Record<string, string[] | undefined> | undefined
    const listed = categories?.[status]?.[0]
    if (listed !== undefined) {
      name = listed
    } else if (!options.some((option) => option.name === status)) {
      return refuse(`no status is mapped to the category ${status}: map a status for \`${status}\` in \`board.yaml\``)
    }
  }
  const option = options.find((candidate) => candidate.name === name)
  if (option === undefined) return refuse(`${where} has no Status option named "${name}"`)
  return option
}

const SET_STATUS = `mutation SetStatus($project: ID!, $item: ID!, $field: ID!, $option: String!) {
  updateProjectV2ItemFieldValue(input: {
    projectId: $project, itemId: $item, fieldId: $field, value: { singleSelectOptionId: $option }
  }) { projectV2Item { id } }
}`

/** The words of a write that GitHub refused: the missing permission when that is what it said. */
function writeRefusal(error: ApiError, project: ProjectFound): string {
  const where = projectName(project)
  const said = plain(error.said)
  const denied =
    error.status === 403 ||
    error.status === 404 ||
    error.cls === 'auth' ||
    /not accessible|not been granted|permission|forbidden/i.test(said)
  if (!denied) return `GitHub refused the write${said === '' ? '' : `: ${said}`}`
  if (error.scopes === null) return projectAccess(where)
  if (!error.scopes.includes('project')) return lacksProjectScope(where)
  return `GitHub would not let the token write to ${where}${said === '' ? '' : `: ${said}`}`
}

/**
 * Sets the Status of the item `itemId` of `project` to `status` (a category or an option's name). `version` is what the
 * caller last saw: its item half is checked against the item as GitHub has it now. 401, a rate limit and a network
 * failure throw; any other refusal of GitHub is an answer.
 */
export async function writeStatus(
  env: ProjectEnv,
  target: { project: ProjectFound; itemId: string },
  status: string,
  version: string | null | undefined,
): Promise<ApplyResultInput> {
  const { project, itemId } = target
  const option = optionOf(env, project, status)
  if ('outcome' in option) return option
  const was = await readItem(env.api, project, itemId, env.statusField)
  if (was === null) return refuse('the item no longer exists')
  if (!isDraft(was) && was.content.issue.pullRequest) return refuse('A pull request is read-only here')
  const before = taskOfItem(env, was)
  if (version !== undefined && version !== null && splitVersion(version).item !== was.updatedAt) {
    return { outcome: 'conflict', current: before }
  }
  if (was.status === option.name) return { outcome: 'ok', files: [], items: [], task: before, version: before.version }

  try {
    const answer = await env.api.graphql(SET_STATUS, {
      project: project.id,
      item: itemId,
      field: project.field.id,
      option: option.id,
    })
    if (answer.errors.length > 0) {
      const said = answer.errors.map((error) => error.message).join('; ')
      throw new ApiError('other', said, 200, null, said, answer.scopes)
    }
  } catch (error) {
    if (!(error instanceof ApiError)) throw error
    if (error.status === 401 || error.cls === 'rate_limit' || error.cls === 'network') throw error
    return refuse(writeRefusal(error, project))
  }

  const now = await readItem(env.api, project, itemId, env.statusField)
  if (now === null) return refuse('the item no longer exists after the write')
  const task = taskOfItem(env, now)
  env.note(task, madeOf(env, now))
  return { outcome: 'ok', files: [], items: [effectOf(before, task)], task, version: task.version }
}
