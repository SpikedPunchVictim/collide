---
id: ts-0347-ms
kind: task
status: done
title: "Stop a run that retries before its first model answer"
owners: []
links:
  - { type: blocked-by, to: ts-0346-bt }
---

## Goal

End a run that hangs because its profile or allowlist lacks a host, with a message that says so (S14 Q4: `claude`
retried up to 10 times instead of failing, measured).

## Success criteria

- A phase that reports retries and gets no model answer for longer than a set time is stopped, and its failure says
  the profile or the hosts list may lack a host, naming refused hosts if there are any.
- The time is a constant with its reason beside it, longer than the start deadline of `ts-0340-sf`.
- A retry after a first answer never triggers the rule.

## Tests

- A fake agent that only retries, one that answers late but in time, and one that retries after its first answer.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3f: Whole-process containment.
- Dogfooded via `collide/review-agy` (`run-1798626371224-418`, `db10667a`, passed straight through R1 clean); c1–c3 all met. Verified: `agent_feed::tests` 18/18, `claude_adapter -- retry_stall` 5/5, `names: ok`. Carry (`r1-B-1`, non-blocking): `<synthetic>` assistant line with non-empty text would clear `retrying_before_answer`.
