---
id: ts-0545-ch
kind: task
status: done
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
- Up and down buttons at the foot of the message box go to the person's previous and next message, and mark it. A
  count says which one is in view. Option with an arrow key does the same when the box is empty.
- From the last message, down goes to the end of the conversation. A button with nowhere to go is off.
- A reply that arrives while the person reads back does not move the text. The down button shows that it is there. A
  person at the end follows the conversation.
- What is typed survives an update, and so does the cursor. Enter sends, and Shift with Enter starts a new line.
- The message box is one frame: the text at its full width, and a row at the foot with the arrows at the left and an
  icon at the right that sends. The icon has a spoken name and a tip. Sending keeps the cursor in the box.
- The box opens when it gains focus, to about four lines and to the full width of the chat, then grows with the text
  to about a third of the window. Left empty, it goes back. A draft keeps it open.
- A button beside send gives most of the chat to the box. There Enter starts a new line, Command with Enter sends, and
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

### Built (2026-12-23)

- `app/src/chat/Chat.tsx` is the component and `turns.ts` holds what a conversation is and where the arrows go. It
  takes the turns, the draft, what sending does and a page's own actions under a reply. No page uses it yet: the Desk
  (`ts-0459-nj`) is the first.
- The chat follows the end until the person moves up. A move down never counts as leaving it, because the end moves
  away by itself while messages get their real heights.
- Messages out of view are skipped by the browser (`content-visibility`), so all of them stay in the page for an arrow
  to find. With 400 messages, an arrow lands on its message, and each key typed draws in under 50 ms.
- The browser tests load it alone, with `chat=<count>` on the fake page's address.
