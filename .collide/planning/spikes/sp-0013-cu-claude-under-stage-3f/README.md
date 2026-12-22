# sp-0013-cu: Claude under Stage 3f's sandbox (S16)

Real Claude Code runs inside Collide's Seatbelt profile and egress proxy, with Claude's own sandbox off (`ts-0333-np`).
`record.md` has the results. The harness is `host/tests/adapters/claude/spike_3f.rs`: opt-in, ignored in a normal test
run. It spends a little of the signed-in account's quota.

1. Make a private folder and sign in to it (the owner's step):
   `CLAUDE_CONFIG_DIR=<config folder> claude auth login`.
2. Run a scenario (`control`, `f3-default`, `f3-mach`, `e3-task`, `f3-task`, `f3-probes`):

   ```sh
   SPIKE_3F=f3-probes SPIKE_MACH=com.apple.SecurityServer SPIKE_MODEL=haiku SPIKE_MAX_USD=0.30 \
     SPIKE_CONFIG=<config folder> SPIKE_OUT=<results folder> \
     cargo nextest run -p collide-host --test claude_adapter --run-ignored only -E 'test(spike_3f)'
   ```

3. Read `facts.json`, `stdout.log` and `egress.jsonl` in the results folder. The test passing means only that the
   harness finished; it asserts nothing about the walls.
4. Sign out: `CLAUDE_CONFIG_DIR=<config folder> claude auth logout`.

Raw captures are in the git-ignored `out/`.
