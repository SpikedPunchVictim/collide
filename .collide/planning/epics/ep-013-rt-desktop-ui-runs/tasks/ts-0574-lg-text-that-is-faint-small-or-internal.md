---
id: ts-0574-lg
kind: task
status: done
title: "Fix text that is faint, too small or internal"
owners: []
links: []
---

## Goal

Small faults of reading, found on several pages.

## Success criteria

- In light mode the names of unselected pages (measured 4.23) and the waiting count (4.09) reach 4.5 to 1.
- No text a person has to read is under 12 px, among it the branch and a run's state. `--text-2xs` is 11 px today.
- The two Claude version numbers leave the Overview. Settings > Agents keeps them and says what each is. A version outside
  the tested range still shows a warning where a run is started.
- No page names a stage of the plan. "Details for engineers" gets a name that says what is in it.
- On Settings > Agents nothing touches the panel's edge: the page has the same space around it as General.

## Tests

- The contrast test covers both pairs. Unit: no page's text has "Stage" and a number; the version words in Settings.
- Browser: Settings > Agents at 1280 and at 800.

## Notes

- From the UX review of the real app, 2026-12-26 (owner asked for the findings as tasks, 2026-12-27).
- `app/src/index.css`, `app/src/frame/Frame.tsx`, `app/src/settings/AgentsTab.tsx`, `app/src/loop/words.ts`,
  `app/src/planning/PlanningView.tsx`. "Stage 9d" on the empty board is `ts-0571-eb`.
- Measure the contrast again first: the ocean blue and the rows came in around the same time.

### Built (2026-12-27)

- Bumped `--text-2xs` from `11px` to `12px` in `app/src/index.css` (and updated `app/test/style-scan.test.ts`).
- Removed normal Claude version chips from the Overview in `app/src/overview/OverviewPage.tsx` while keeping the out-of-range warning where runs start.
- Removed user-facing `Stage N` wording in `app/src/planning/PlanningView.tsx` and `app/src/drawer/EpicDrawer.tsx`, renamed "Details for engineers" to "Ids, paths and raw data" (`app/src/drawer/model.ts`, `app/src/drawer/EpicDrawer.tsx`) and "Config files and paths" (`app/src/settings/GeneralTab.tsx`), and added padding to `app/src/settings/AgentsTab.tsx`.
- Tests: `contrast.test.ts` (41 pairs, light and dark), `style-scan.test.ts`, `epics-page.test.tsx`, `planning-page.test.tsx`, `drawer.test.tsx`, and `loop-view.test.tsx` all passed.
