# Review strategy: best practices

For whoever implements a review-and-fix loop in Collide, person or agent: the built-in `collide/review` workflow
(plan 0.4, the built-in `collide` pack; 0.7, the pack manifest; Stages 8 to 12) or a pack's own loop.

**Where this comes from.** A read-only study of Orchard, an agent-built project that ran this loop by hand from
2026-09 to 2026-11: about 1,100 round records, 10,000 findings and 535 agent transcripts. The owner accepted its
proposals on 2026-11-29. The numbers behind each rule are under Evidence, at the end.

**How to read it.** The loop has the fewest states that work: one data shape, one decision function, one destination
per finding. Follow the rules literally. If a case seems to need a new state, first try to express it as a finding
destination or as an option on an owner question. If it still needs one, raise it with the owner; do not add it.

## The rules

1. Stop on blocking findings, never on finding counts.
2. Check acceptance before the work closes or lands.
3. Every finding ends in exactly one destination. Nothing is dropped silently.
4. Reviewers are fresh, read-only and get one identical brief. The brief never says what is at stake.
5. The round budget is a backstop. At the budget, ask the owner, who can allow more rounds.
6. A finding that would undo an earlier decision goes to the owner.
7. Record who found each finding, and which earlier round missed it.

## Words

- **Chain**: every round for one change, from the first review to done or stop.
- **Round**: one review, its adjudication and the decision after it. Rounds are numbered from 1. A fix is not a
  round; the review after it is.
- **Clean round**: a round with no accepted blocking finding.
- **Reviewer**: a read-only agent that reviews. It never edits. Each reviewer in a round has a label (`A`, `B`), and
  the round record maps each label to its model, so same-model and mixed pairs are recorded the same way.
- **Adjudicator**: the agent that checks each finding against the code and decides it. Never a reviewer or the fixer.
- **Fixer**: the agent that changes code for accepted findings.
- **Owner**: the person. Asked only at the points this guide names.

## Data

### Finding

| Field | Set by | Value |
|---|---|---|
| `id` | reviewer | `r<round>-<reviewer label>-<n>`, as `r1-A-3` |
| `claim` | reviewer | One sentence: what is wrong. |
| `evidence` | reviewer | File and symbol; command run and its output. |
| `severity` | reviewer | `high`, `medium` or `low`. Severity never decides blocking. |
| `blocking` | reviewer, then adjudicator | `yes` or `no`, by the test below. |
| `producer` | reviewer | File and symbol of the product code that feeds the triggering input, or why none exists. |
| `found_by` | adjudicator | Every reviewer label that raised it, after merging duplicates. |
| `verdict` | adjudicator | `accepted`, or `dismissed` with a reason. |
| `destination` | adjudicator | `fix`, `closing-fix`, `carry` or `dismissed` (see Destinations). |
| `reverses` | adjudicator | The id of an earlier accepted finding or owner ruling this would undo; else empty. |
| `missed_in` | adjudicator | The earlier round that should have caught it; else empty. |

### Blocking

A finding is blocking only when all three hold:

1. It is a defect in product behavior. Tests, coverage, wording, docs and style are never blocking.
2. It is in the change's range: code the chain changed, or must change to meet its acceptance criteria.
3. It has a producer: product code, named by file and symbol, that can feed the input that triggers it. A
   contrived input that no product code produces is not blocking.

Everything else is non-blocking, however true. Unmet acceptance is not a blocking finding; the acceptance check
catches it (rule 2).

### Acceptance item

One per acceptance criterion of the task: `id`, `text`, `status` (`met`, `unmet` or `unverified`) and `evidence`.

- **Met** means shown through the product's public path, not through a test seam or a synthetic input alone.
- An item that needs the owner's confirmation is met only when that confirmation is recorded.

### Round record

One per round, kept with the chain:
- the reviewers (label and model) and the brief, as one file that every reviewer got;
- each reviewer's report, verbatim;
- every finding with all its fields;
- the decision and its reason.

## Destinations

The adjudicator gives every accepted finding exactly one destination. The round record lists each.

| Destination | When | What happens |
|---|---|---|
| `fix` | Blocking. | The next fix changes it. |
| `closing-fix` | Non-blocking, small and in range, and the chain has had no closing fix. | The closing fix changes it. |
| `carry` | Non-blocking and larger or out of range; or non-blocking after the closing fix. | Goes to another task: a new item linked to this one, or folded into an existing task. The chain's done lists it. |
| `dismissed` | The adjudicator rejects the finding. | Recorded with the reason. Later briefs list it, so it is not raised again. |

## The loop

```
REVIEW --> ADJUDICATE         (or ASK, if a report stays incomplete)
ADJUDICATE --> decide()
decide() --> FIX | CLOSING_FIX | REVIEW | ACCEPTANCE | ASK
FIX --> REVIEW                (or ASK, if a blocking finding could not be fixed)
CLOSING_FIX --> decide()
ACCEPTANCE --> DONE           (or ASK, if any item is unmet or unverified)
ASK --> whatever the owner picks
```

### decide()

Runs after every adjudication and after the closing fix. The first matching row wins.

| # | When | Next |
|---|---|---|
| 1 | The last round has an accepted finding with `reverses` set. | ASK: reversal |
| 2 | The last round has an accepted blocking finding, and `round >= budget`. | ASK: budget |
| 3 | The last round has an accepted blocking finding. | FIX |
| 4 | No closing fix yet, and some accepted finding has destination `closing-fix`. | CLOSING_FIX |
| 5 | The closing fix changed product behavior and no round has reviewed it yet. | REVIEW |
| 6 | Clean rounds in a row `< clean_rounds`. | REVIEW |
| 7 | Otherwise. | ACCEPTANCE |

The same rules as code:

```ts
function decide(chain: Chain): Next {
  const last = chain.lastRound
  if (last.accepted.some((f) => f.reverses)) return { ask: 'reversal' }
  if (last.accepted.some((f) => f.blocking)) return chain.round >= chain.budget ? { ask: 'budget' } : 'FIX'
  if (!chain.closingFixDone && last.accepted.some((f) => f.destination === 'closing-fix')) return 'CLOSING_FIX'
  if (chain.closingFixChangedBehavior && !chain.closingFixReviewed) return 'REVIEW'
  if (chain.cleanStreak < chain.cleanRounds) return 'REVIEW'
  return 'ACCEPTANCE'
}
```

`cleanStreak` counts clean rounds in a row. A FIX resets it to 0.

### Parameters

| Parameter | Default | Note |
|---|---|---|
| `budget` | 5 review rounds | A launch parameter (`review_budget`). The owner can pre-approve more at launch. |
| `clean_rounds` | 1 | 2 for security-sensitive work: a launch parameter, set from the task. |
| Reviewers at round 1 | 2, different models | Same-model pairs are allowed. |
| Reviewers from round 2 | 1 | The strongest model. |

### Each state

**REVIEW.** Start every reviewer in a new session; never continue one into a later round. All reviewers in a round
get the same brief, byte for byte, and run the same checks. If a report lacks a required section, resume that same
session once with "finish the report". If it is still incomplete, ASK.

**ADJUDICATE.** For each finding: merge duplicates into one finding with `found_by` listing every reviewer that raised
it, check it against the code, set `verdict`, `blocking`, `destination`, `reverses` and `missed_in`. The adjudicator
may overrule a reviewer's `blocking`. It records why, and the round record shows it to the owner as a split. The run
does not wait for the owner on a split.

**FIX.** The fixer gets only findings with destination `fix`. It changes only what they need. For each one it reports
`fixed`, or `not fixed` with a reason. Any blocking finding not fixed goes to ASK. A fix that needs new scope (a
rewrite, a new feature) is not a fix: the fixer reports it `not fixed`, and the adjudicator gives the new scope its own
task as a `carry`.

**CLOSING_FIX.** Runs at most once per chain. The fixer applies the `closing-fix` findings and reports whether it
changed product behavior. If it did, one more review round runs (row 5). Findings raised after the closing fix that
are not blocking go to `carry`.

**ACCEPTANCE.** A fresh, read-only agent that has not taken part in the chain checks every acceptance item and sets
its status with evidence. All met: DONE. Any unmet or unverified: ASK, showing the list. Only a chain that passed
ACCEPTANCE may land without the owner (`autoLand`).

**ASK.** Show the cause, the round record and the options, the recommended option first and tagged `(Recommended)`.

| Cause | Options |
|---|---|
| reversal | Accept the reversal (FIX); reject it (the finding becomes `dismissed`, then decide()); stop. |
| budget | Allow N more rounds (budget + N, then FIX); done with the blocking findings as carries (ACCEPTANCE); stop. |
| could not fix | Give guidance (FIX); carry it (ACCEPTANCE); stop. |
| incomplete report | Re-run the round (REVIEW); stop. |
| acceptance | Fix the unmet items (each becomes a blocking finding, then FIX); done with them as carries (DONE); stop. |

**DONE.** The task is done, with its carries listed on it. A carry does not hold the task or its epic open.

**STOP.** The chain ends where it is. The round records stay; the owner decides what comes next.

## Briefs

The brief is one file per round, given to every reviewer in that round.

| The brief includes | The brief never includes |
|---|---|
| The change's range (base and head). | Earlier verdicts, or how many findings earlier rounds had. |
| The task's acceptance criteria, every round. | That this round could close the chain, or any other stakes. |
| The blocking test, word for word from this guide. | Which reviewer found what. |
| The report format and its required sections. | Instructions for one reviewer only. |
| Findings dismissed so far, with their reasons. | |
| The author's handoff, labelled "claims to test, not facts". | |

**Required report sections:** verdict; findings, each with the reviewer-set fields above; acceptance, each item
`met`, `unmet` or `unverified` with evidence; checks run, with commands and results. Zero findings is a valid report.
A padded review is worse than an empty one.

## What to measure

Compute these from the round records, per chain and per reviewer model:
- rounds to done, and how chains ended (done, stop, budget);
- findings per round, and the accepted and dismissed share per reviewer;
- unique findings per reviewer, from `found_by`;
- misses per reviewer model, from `missed_in`;
- for pairs, what the second reviewer adds: findings only the weaker reviewer found, as a share of what the better
  one found. Record the pair type (same model or mixed) with it.

Whether a same-model pair finds as much as a mixed pair is still open (see Evidence). These records answer it.

## Mistakes this guide prevents

| Mistake | What happened in Orchard | Rule |
|---|---|---|
| Stopping on finding counts | Counts fell slowly and never reached zero. | 1 |
| Closing on clean rounds alone | Three tasks were marked done with acceptance unmet; their closing fixes changed only comments. | 2 |
| Rewrites sent as fixes | A 19-round chain: a rewrite arrived as a fix, and findings came back. | FIX: new scope is a carry |
| Bouncing between two options | A 16-round chain held 19 of 38 measured reversals. | 6 |
| Briefs that state the stakes | A brief said a clean round closes the chain; the reviewer returned clean with its key checks never compiled. | 4 |
| Asking the owner before each extra round | The asks blocked progress; the owner pre-approved up to 10 rounds. | 5 |
| One reviewer verifies, the other only reads | The second opinion was not equal. | 4 |
| Misses never written back | Recorded in about 1% of rounds, so reviewers were never measured. | 7 |

## Where the plan differs today

The owner accepted these changes on 2026-11-29. The next plan revision brings the plan in line. Until then, this guide
describes the target.

| The plan today | This guide |
|---|---|
| `collide/review` stops to `ask_human` when a round leaves as many open findings as the round before (0.4, the built-in `collide` pack; `packs/collide/pack.yaml`). | No count guard. Stop on blocking findings (rule 1). |
| `collide/review` goes review, then fix or close. | Adds ADJUDICATE, CLOSING_FIX and ACCEPTANCE. |
| `collide/review` declares `autoLand: { outcomes: [closed] }` with no acceptance check (0.7, `autoLand:`). | Lands without the owner only after ACCEPTANCE. |
| Two identical fan-out instances are refused at launch (0.7, phase kinds). | Same-model reviewer pairs are allowed, labelled `A` and `B`. |

## Evidence

From the Orchard study, 2026-11-29. "About" marks an estimate from keyword counts.

- **Counts never reach zero.** Findings per round: 14.1 at round 1, 9.6 at round 2, 7 at round 3, 6.4 from round 13.
  A count guard like `collide/review`'s, run on Orchard's records, fires in 54% of multi-round chains, mostly at
  round 2.
- **The blocking test ended long chains.** Before it: chains of 21, 19 and 16 rounds. After it (398 chains): median 2
  rounds, p90 4, maximum 10. In Orchard's own labelled sample of 865 findings, 19% were code defects with a producer;
  most of the rest were real but not blocking.
- **Clean rounds do not mean done.** An audit of five tasks marked done found three not done: an acceptance item met
  only on synthetic input, an owner confirmation never given, and a public path left unvalidated behind a test seam.
  Every round had been clean, because none of these is a code defect with a producer.
- **Briefs leak.** About 20% of later-round briefs stated the prior verdict or the stakes.
- **Partial reports.** 14% of the faster model's reviewers had to be told to finish the round; under 1% of the
  stronger model's.
- **Misses.** "What the review missed" was filled in after the fact in 12 of 1,110 records.
- **Cost.** The loop (reviews, fixes, closing fixes, records) was about 71% of agents and 56% of agent-minutes.
- **Same model or mixed.** Round-1 pairs:

  | Pair | Rounds | Findings | Found by both (median) | What the 2nd reviewer adds (median) |
  |---|---|---|---|---|
  | Opus + Opus | 4 | 49 | 47% | 21% |
  | Opus + Sonnet, all | 39 | 465 | 40% | 25% |
  | Opus + Sonnet, identical briefs stated | 14 | 147 | 46% | 22% |

  No difference shows (p = 0.35, and 0.51 against the identical-brief rounds), but four same-model rounds from one
  task family cannot decide it. About 20 rounds per pair type would show a 15-point gap. The owner's experience is
  that mixed pairs find more, so mixed is the default.
