---
id: ts-0531-qa
kind: task
status: done
title: "Answer a request in the Queue's list"
owners: []
links: []
---

## Goal

A person who presses a request in the Queue has answered it, or sees at once that they have not. The list shows "The agent
asks to use Read" with only "Open the run"; Allow and Deny are on the next screen, which took seconds to appear with no
sign that it was loading. In the dogfood the owner took the request for answered, and the run waited for hours
(run-1798035173292-0, 2026-12-23).

## Success criteria

- A permission request in the list has its own Allow and Deny, with what is asked for in full beside them.
- "Open the run" shows at once that it is loading, and says so when it fails.
- An answer says it was taken, or why not, where it was pressed.

## Tests

- A request answered from the list; a slow and a failed load of the run; an answer the daemon refuses.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. `app/src/runs/QueuePage.tsx`.

### Built (2026-12-23)

- A permission or host request of a run the page does not follow shows its whole card in the list, with its answers and
  "Open the run". The card says that the answer is being sent, or why it was not taken. When the card has left, its
  place says what the answer did; the page's banner says it when no card is there to say it.
- Opening a run says so at once and until its cards are read. The page used to say that the Queue was clear meanwhile.
- Allow and Deny said nothing after a press before this; they now have words of their own.
