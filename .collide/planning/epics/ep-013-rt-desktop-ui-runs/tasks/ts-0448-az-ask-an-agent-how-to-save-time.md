---
id: ts-0448-az
kind: task
status: done
title: "Ask an agent how to save time on a step"
owners: []
links:
  - { type: blocked-by, to: ts-0404-rf }
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Build the Optimize… agent (0.11; notes 24, 27 and 28).

## Success criteria

- Its launch line holds no write tool and no Bash; the repo and the store of runs are unchanged after it.
- Its options come back in a checked shape with effort, saving, risk and sources; an answer that does not fit is shown
  as such.
- "No spend cap" and "No time limit" are off at each opening. With them on, the repo's budget still stops it.

## Tests

- A fake agent; the launch line; the budget stop.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
- The shape of the options is this item's decision: write it here.

### Decision: checked shape of Optimize options

Defined in `core/src/optimize.rs` (`OptimizeAnswer`, `OptimizeOption`, `parse_optimize_answer`) with
`#[serde(deny_unknown_fields)]` and mirrored by `checkOptimizeAnswer` in `app/src/runs/optimize.ts`:

```json
{
  "summary": "Optional non-empty overview of what was found",
  "options": [
    {
      "id": "opt-1",
      "title": "Non-empty short title",
      "how": "Non-empty concrete change to make",
      "effort": "Non-empty effort estimate",
      "saving": "Non-empty saving estimate",
      "risk": "Non-empty risk and tradeoff",
      "sources": ["https://... or repo/relative/path"]
    }
  ],
  "sources": ["https://... or repo/relative/path"]
}
```

- A single wrapping ```` ```json ... ``` ```` fence is unwrapped before parsing.
- Unknown fields at either level are rejected.
- `title`, `how`, `effort`, `saving`, `risk` must be present and non-empty after trimming.
- `sources` must be present on every option as an array of non-empty strings (may be empty when an option relies only on
  the run timings). Top-level `sources` and `summary` and per-option `id` are optional; if present they must be
  non-empty.
- `options` may be empty only when `summary` is present and non-empty.
- Replies that fail validation end as `OptimizeEnd::InvalidAnswer { problem, raw_text }` and are displayed as invalid
  with the reason and raw text in `OptimizeDialog`.
- Dogfooded via `collide/review-agy` (`run-1798638906774-976`, `80d6a24a`); c1–c3 all met. Verified: `collide-core --lib optimize` 4/4, `collide-host --lib optimize` 5/5, `collide-host --test optimize` 6/6, `names: ok`, `@collide/app` typecheck + `optimize.test.ts` 5/5, Playwright `fake-optimize.spec.ts` 3/3.
