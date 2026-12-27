# Collide planning

This folder is Collide's shared planning root. It holds the build tasks (`epics/`) and the spike records
(`spikes/`) that Collide's own `collide/plan` markdown provider reads, in the layout of `IMPLEMENTATION_PLAN.md` 0.10.
`collide tasks --ready` lists what can start, and `collide task` changes an item.

For how items, ids, links, statuses, spike records and the plan fit together, read
[`docs/tasks-and-docs.md`](../../docs/tasks-and-docs.md).

## The queue

Every stage up to Stage 11 is split into items. The plan's **Items** list under each stage gives them in order, with
what each one waits for. The stages come in this order: the rest of 3f, 7, 8, 9a and 9b; then 10; 9d; 9c; 3g; 9e; 11.
The owner moved some items to the front on 2026-12-23. After the Tracks items (`ts-0402-zz` to `ts-0405-fy`) and the
last dogfood tasks come, in this order:

1. The Overview: `ts-0531-qa`, `ts-0540-ov`, `ts-0542-wv`, `ts-0546-bw`, `ts-0543-rt`, `ts-0565-mn`,
   `ts-0566-rw`.
2. The Desk: `ts-0361-yk`, `ts-0503-cp`, `ts-0408-gp`, `ts-0458-qm`, `ts-0545-ch` (the
   shared chat), `ts-0459-nj`, `ts-0461-sr`. Then the run's Output tab and its pause: `ts-0555-ot`,
   `ts-0556-pz`. Then the ocean blue for what waits: `ts-0559-oc`.
3. Planning as a conversation: `ts-0409-wr`, `ts-0407-vs`, `ts-0411-kt`, `ts-0433-fz`, `ts-0434-fh`, `ts-0544-pc`.
4. Events, pills, and workflows made for a request: `ts-0506-ev`, `ts-0467-ym`, `ts-0558-ms`, `ts-0494-tf`,
   `ts-0498-hb`, `ts-0499-dk`, `ts-0504-sg`, `ts-0505-rw`.
5. The status bar, then usage: `ts-0564-sb`, `ts-0394-we`, `ts-0442-er`, `ts-0562-us`, `ts-0563-sp`.
6. The findings of the UX review of 2026-12-26: `ts-0567-gc` (a bug), `ts-0568-tb`, `ts-0571-eb`, `ts-0569-wk`,
   `ts-0570-rs`, `ts-0561-lk`, `ts-0573-ft`, `ts-0574-lg`, `ts-0572-oa`. The owner has not placed this group yet.

The order is provisional until the dogfood, `ts-0320-zv`, has measured where time goes. Stages 12 to 15 are not split.

To take an item: pick the first startable one, set it `active`, and read only that file and the sections it names. Items
whose title ends in "(owner)" or names a cap are the owner's to start.
