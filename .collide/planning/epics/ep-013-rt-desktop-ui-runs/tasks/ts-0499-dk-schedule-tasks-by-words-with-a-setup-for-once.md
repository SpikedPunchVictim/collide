---
id: ts-0499-dk
kind: task
status: ready
title: "Schedule tasks by words, with a setup used once"
owners: []
links:
  - { type: blocked-by, to: ts-0498-hb }
  - { type: blocked-by, to: ts-0363-by }
  - { type: blocked-by, to: ts-0376-wj }
  - { type: blocked-by, to: ts-0468-xa }
---

## Goal

"Schedule these tasks for a run: use these agents for building, those two for the review rounds, and make a PR after"
runs the tasks in view that way (owner, 2026-12-23). What the person says for one launch goes before their saved
configuration, and does not change it.

## Success criteria

- The words become a plan card, and nothing starts before the person presses Start on it. It lists the tasks in order
  with those that cannot start and why, who builds, who reviews and how many rounds, the budget for each and in all,
  how many run at once, and what happens at the end.
- Each value on the card can be changed by hand, and says where it comes from: "your words", or the settings layer.
- A name the person uses for an agent or model is looked up in their aliases. One that is not known is asked about, and
  never guessed. One that cannot do the job (an agent that may not write yet) is refused with the reason.
- The setup belongs to that launch: no file changes, the runs' records hold it, and a resume or a re-prompt uses it.
  "Save this setup" makes it a profile.
- It cannot loosen the sandbox, the guards, the allowed hosts or trust. Those keep their own settings and prompts.
- "Make a PR after" needs no setting and no more detail (owner, 2026-12-23): it is as asking an agent in a terminal. An
  agent that knows the finished work writes the branch name, title and description in the repository's own style, and
  opens the PR. Unless the words say otherwise it is one PR for the feature, with the runs' commits on one branch.
- The person sees one result, "PR opened", with its link, checks and what each task added. If a task failed or a check
  is red, it says so and asks whether to open the PR without it.
- Agents or models of any vendor may be named for each role.
- The same launch can be made with no agent, from the launch dialog and with `collide run`.

## Tests

- Core: a one-launch layer over each settings layer, and every key it may not hold.
- Host: a group with two builders and two reviewers on fakes gets the agents of the card; a restart in the middle.
- Browser case with a fake agent: focus, schedule, change one value, start; and an unknown agent name.

## Notes

- IMPLEMENTATION_PLAN.md: 0.7 (settings layers, profiles), 0.11, Stages 8, 9a, 9e and 11.
- It keeps the plan's rule that no tool of the in-app agent launches: the agent fills the card and the person starts it.
- Also uses `ts-0467-ym` (order and cap) and `ts-0478-ur` (a PR for a run). The PR for a feature is built here.
- A run's agent is signed out of git, so it cannot push. Proposed: the agent writes the PR, and Collide pushes the branch
  and opens it as the person, whose words asked for it. The card shows the repository and the branch first.
- Helium and neon in the owner's example are Gemini models. Read-only reviewers of another vendor are built
  (`ts-0330-hq`). Only Claude Code writes code today: a Gemini builder needs Stage 3g (`ts-0451-xe` to `ts-0454-br`) and
  its adapter, which the plan has last, after opencode and pi. Schedule with Claude builders does not wait for it.
