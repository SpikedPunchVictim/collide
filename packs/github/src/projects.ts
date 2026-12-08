// The lookup of one GitHub Projects v2 project: its id and title, and the field that holds the status, with its
// options. What GitHub's GraphQL answers here, and how it tells a user's project from an organisation's, is inferred
// from its documentation, to be checked in the owner's live run (`ts-0302-kg`).
import { ApiError } from './api.ts'
import type { ApiClient, GraphqlError } from './api.ts'

/** A project the board names: its owner (a user or an organisation) and its number. */
export interface ProjectRef {
  owner: string
  number: number
}

/** A project as the board writes it in a reason and in a draft's key: `<owner>/projects/<n>`. */
export const projectName = (project: ProjectRef): string => `${project.owner}/projects/${project.number}`

/** Whether `project` is the one named by an owner (a login is not case sensitive) and a number. */
export const sameProject = (project: ProjectRef, owner: string, number: string): boolean =>
  project.owner.toLowerCase() === owner.toLowerCase() && project.number === Number(number)

export const PROJECT_FIX = 'run `gh auth refresh -s project`'

/**
 * A classic token reads Projects with `project`. That `read:project` is enough to read and `project` is needed only to
 * write is inferred, to check in the owner's live run: until then a board that names a project demands `project`.
 */
export const lacksProjectScope = (project: string): string =>
  `the token has no \`project\` scope, which ${project} needs: ${PROJECT_FIX}`

/** A fine-grained token has no scope to name: it needs access to the project. */
export const projectAccess = (project: string): string =>
  `the token needs access to the project ${project} (GitHub refused it)`

/** One option of the status field. */
export interface StatusOption {
  id: string
  name: string
}

/** What the lookup found of a project, kept for the items that read and write it. */
export interface ProjectFound extends ProjectRef {
  id: string
  title: string
  field: { id: string; name: string; options: StatusOption[] }
}

/** What the lookup made of the answer. */
export type ProjectResult =
  | { kind: 'found'; project: ProjectFound }
  /** No such owner or project, or the token cannot see it: GitHub answers the same for both. */
  | { kind: 'not_found' }
  /** GitHub refused the token the project, in these words. */
  | { kind: 'refused'; said: string }
  | { kind: 'no_field' }
  | { kind: 'not_single_select' }

export interface ProjectLookup {
  result: ProjectResult
  /** `X-OAuth-Scopes` of the answer: null when it had none. */
  scopes: string[] | null
}

/**
 * The project under the owner as a user and as an organisation in one query: GitHub answers null, with a `NOT_FOUND`
 * error, for the side that is not the owner's kind. `field(name:)` is the status field by its name.
 */
export const PROJECT_LOOKUP = `query ProjectLookup($owner: String!, $number: Int!, $field: String!) {
  user(login: $owner) { projectV2(number: $number) { ...ProjectParts } }
  organization(login: $owner) { projectV2(number: $number) { ...ProjectParts } }
}
fragment ProjectParts on ProjectV2 {
  id
  title
  field(name: $field) {
    __typename
    ... on ProjectV2SingleSelectField { id name options { id name } }
    ... on ProjectV2Field { id name }
    ... on ProjectV2IterationField { id name }
  }
}`

export const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

export const shapeError = (name: string): ApiError =>
  new ApiError('other', `GitHub answered ${name} in a shape Collide does not know`, 200)

/** The options of a single-select field: each with an id and a name. */
function optionsOf(raw: unknown, name: string): StatusOption[] {
  if (!Array.isArray(raw)) throw shapeError(name)
  return raw.map((option: unknown) => {
    if (!isRecord(option) || typeof option.id !== 'string' || typeof option.name !== 'string') throw shapeError(name)
    return { id: option.id, name: option.name }
  })
}

/** The project of an answer, from whichever side holds it; undefined when neither does. */
function projectOf(data: Record<string, unknown>, ref: ProjectRef): ProjectResult | undefined {
  const name = projectName(ref)
  for (const side of [data.user, data.organization]) {
    const project = isRecord(side) ? side.projectV2 : null
    if (project === null || project === undefined) continue
    if (!isRecord(project) || typeof project.id !== 'string' || typeof project.title !== 'string') {
      throw shapeError(name)
    }
    const found = project.field
    if (found === null || found === undefined) return { kind: 'no_field' }
    if (!isRecord(found) || typeof found.id !== 'string' || typeof found.name !== 'string') throw shapeError(name)
    if (found.__typename !== 'ProjectV2SingleSelectField') return { kind: 'not_single_select' }
    const options = optionsOf(found.options, name)
    const kept = { id: found.id, name: found.name, options }
    return { kind: 'found', project: { ...ref, id: project.id, title: project.title, field: kept } }
  }
  return undefined
}

/** An error that says GitHub refuses the token, as against one that says there is nothing there. */
const refuses = (error: GraphqlError): boolean =>
  error.type === 'FORBIDDEN' ||
  error.type === 'INSUFFICIENT_SCOPES' ||
  /not accessible|not been granted/i.test(error.message)

/** An error that says only that this side (user or organisation) or the project is not there. */
const absent = (error: GraphqlError): boolean => error.type === 'NOT_FOUND'

const SAID_MAX = 300

/**
 * Looks one project up. A GraphQL error list that holds only `NOT_FOUND` (the other side of the owner) is no failure;
 * one that holds a refusal is `refused`; one that holds anything else, with no project found, throws an `ApiError`.
 * An `ApiError` of the request itself (a 401, a network failure) goes up as it is.
 */
export async function lookupProject(api: ApiClient, ref: ProjectRef, field: string): Promise<ProjectLookup> {
  const answer = await api.graphql(PROJECT_LOOKUP, { owner: ref.owner, number: ref.number, field })
  const result = projectOf(answer.data, ref)
  if (result !== undefined) return { result, scopes: answer.scopes }
  const refused = answer.errors.filter(refuses)
  if (refused.length > 0) {
    const said = refused.map((error) => error.message).join('; ').slice(0, SAID_MAX)
    return { result: { kind: 'refused', said }, scopes: answer.scopes }
  }
  const others = answer.errors.filter((error) => !absent(error))
  if (others.length > 0) {
    const said = others.map((error) => error.message).join('; ').slice(0, SAID_MAX)
    throw new ApiError('other', `GitHub's GraphQL answer had errors (${said})`, 200, null, said, answer.scopes)
  }
  return { result: { kind: 'not_found' }, scopes: answer.scopes }
}
