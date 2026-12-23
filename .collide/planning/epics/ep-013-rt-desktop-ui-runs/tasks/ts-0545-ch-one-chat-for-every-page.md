---
id: ts-0545-ch
kind: task
status: ready
title: "Build one chat for every page, with arrows between your messages"
owners: []
links: []
---

## Goal

Build the chat once, as one component that every page with an agent uses: the Desk's dock, "Ask the Desk", Comms and
Planning. It is drawn in `docs/mockups/board.html` (`chatHtml`).

## Success criteria

- The component takes a conversation and what sending does. It knows nothing of the page it is on, nor of a vendor's
  agent. A page adds only its own actions under a reply.
- Up and down buttons beside the message box go to the person's previous and next message, and mark it. A count says
  which one is in view. Option with an arrow key does the same when the box is empty.
- From the last message, down goes to the end of the conversation. A button with nowhere to go is off.
- A reply that arrives while the person reads back does not move the text. The down button shows that it is there. A
  person at the end follows the conversation.
- What is typed survives an update, and so does the cursor. Enter sends, and Shift with Enter starts a new line.
- The message box opens to about five lines when it gains focus, then grows with the text to about a third of the
  window. Left empty, it goes back to two lines. A draft keeps it open.
- A button in its corner gives most of the chat to the box. There Enter starts a new line, Command with Enter sends, and
  Escape goes back. The keys are written under the box.
- As the box grows, a person at the end of the conversation stays at the end.
- What the agent did is one line for each reply: the time, the steps and the cost. It opens to the steps.
- Movement is short, happens once for each new message, and is off with reduced motion.

## Tests

- Unit tests for which message is in view, and where each button goes.
- Browser cases over a fake: hop to both ends; a reply while reading back; a draft kept; the box growing and going back;
  the keyboard; reduced motion.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b (Comms) and Stage 9e (the Desk). Asked for by the owner, 2026-12-23.
- A long conversation must stay quick: hopping has to work when only the messages in view are drawn.
