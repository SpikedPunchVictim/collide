// The red line of a review card for the branches and tags a run changed that were not its own (ts-0263-rd; mock note
// 77). Collide cannot tell the run's moves from the person's, so no sentence says the run did it: it says Collide did
// not, and asks the person to check.
import { countOf } from '../lib/format.ts'
import type { RefFinding } from './types.ts'

/** One piece of a finding's sentence: plain, the person's own name or id as code, or the bold lead. */
export interface Piece {
  readonly text: string
  readonly code?: true
  readonly strong?: true
}

const HEADS = 'refs/heads/'
const TAGS = 'refs/tags/'
const SHORT_ID = 7

/** Under Accept on a flagged card: Accept is allowed, and the flag is not cleared by it. */
export const FLAG_STAYS_WORDS = 'Still yours. The flag stays on the run\'s record.'

const plain = (text: string): Piece => ({ text })
const code = (text: string): Piece => ({ text, code: true })
const strong = (text: string): Piece => ({ text, strong: true })

/** A name without its `refs/heads/` or `refs/tags/`, and the word for what it is. */
function named(name: string): { readonly kind: string; readonly short: string } {
  if (name.startsWith(TAGS)) return { kind: 'Tag', short: name.slice(TAGS.length) }
  if (name.startsWith(HEADS)) return { kind: 'Branch', short: name.slice(HEADS.length) }
  return { kind: 'Ref', short: name }
}

const shortId = (id: string) => id.slice(0, SHORT_ID)

const CHECK = ' If you did not {verb} it either, the run did. Check before you accept.'

/** What changed, then the question: one sentence a finding. The strong piece is the lead, as the mock bolds it. */
export function refFindingPieces(finding: RefFinding): readonly Piece[] {
  switch (finding.change) {
    case 'moved': {
      const { kind, short } = named(finding.name)
      return [
        strong(`${kind} `),
        code(short),
        strong(' moved while this run worked, and Collide did not move it.'),
        plain(' It was at '),
        code(shortId(finding.before)),
        plain(' at launch and is at '),
        code(shortId(finding.after)),
        plain(` now.${CHECK.replace('{verb}', 'move')}`),
      ]
    }
    case 'created':
    case 'deleted': {
      const { kind, short } = named(finding.name)
      const [was, did] = finding.change === 'created' ? ['made', 'make'] : ['deleted', 'delete']
      return [
        strong(`${kind} `),
        code(short),
        strong(` was ${was} while this run worked, and Collide did not ${did} it.`),
        plain(CHECK.replace('{verb}', did)),
      ]
    }
    case 'more':
      return [plain(`${countOf(finding.count, 'more branch or tag', 'more branches and tags')} changed.`)]
    case 'not_checked':
      return [plain(`Collide could not check the other branches and tags: ${finding.reason}.`)]
  }
}

/** The pieces as one string, with each piece of code between backticks. */
export function piecesText(pieces: readonly Piece[]): string {
  return pieces.map((piece) => (piece.code === true ? `\`${piece.text}\`` : piece.text)).join('')
}
