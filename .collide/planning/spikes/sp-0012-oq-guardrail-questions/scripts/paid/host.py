#!/usr/bin/env python3
"""sp-0012-paid-gr capture host: starts one headless `claude` the way Collide does (stdio permission protocol),
logs every line both ways, answers `can_use_tool` requests with a named policy, and keeps the spend ledger.

Standard library only. Nothing is written outside the folders named on the command line plus the ledger.

    host.py --label q1-simple --cwd <scratch>/repo --prompt "Run: git status" --policy allow \
            --model haiku --budget 0.05 --out <work>/q1-simple.jsonl

Policies (--policy):
    allow                  allow every request, with updatedInput = the request's input (what Collide sends)
    deny                   deny every request with a message
    rule:<program>         allow; on the FIRST Bash request, also send updatedPermissions
                           [{type: addRules, rules: [{toolName: Bash, ruleContent: "<program> *"}],
                             behavior: allow, destination: session}]
    suggest-session        allow; send the request's own first permission_suggestion with every
                           destination rewritten to `session`
    sandboxed-denynet      as allow-sandboxed, and deny a SandboxNetworkAccess request
    allow-sandboxed        allow, but deny a call whose input has dangerouslyDisableSandbox: true
    deny-after-allow       allow the first request, deny the rest (shows what reaches the host)

Safety: this file refuses (raises) before writing any updatedPermissions entry whose destination is not `session`;
it never passes a bypass flag; it refuses a run that would take the ledger over the cap.
"""
import argparse
import json
import os
import subprocess
import sys
import threading
import time
import uuid

CAP_TOTAL_USD = 5.00
ALLOWED_DESTINATIONS = {"session"}
BASH_PREFIX_DISALLOWED = [
    "CronCreate", "ScheduleWakeup", "RemoteTrigger", "PushNotification",
    "EnterWorktree", "ExitWorktree", "Workflow", "SendMessage",
]


# ---------------------------------------------------------------- ledger
def ledger_total(path):
    """Spent so far: the cost of a finished run, the cap of one that has no END line (a crashed run counts in full)."""
    caps, costs = {}, {}
    if os.path.exists(path):
        for line in open(path):
            parts = line.rstrip("\n").split("\t")
            if len(parts) < 4:
                continue
            _, kind, label, value = parts[:4]
            (caps if kind == "START" else costs)[label] = float(value)
    return sum(costs.get(label, cap) for label, cap in caps.items())


def ledger_write(path, kind, label, value):
    with open(path, "a") as f:
        f.write(f"{time.strftime('%Y-%m-%dT%H:%M:%S')}\t{kind}\t{label}\t{value}\n")


# ---------------------------------------------------------------- policies
def first_word(command):
    words = command.strip().split()
    return words[0] if words else ""


class Policy:
    def __init__(self, name):
        self.name = name
        self.seen = 0
        self.rule_sent = False

    def answer(self, request):
        """The `response` object for one can_use_tool request."""
        self.seen += 1
        tool = request.get("tool_name")
        inp = request.get("input")
        allow = {"behavior": "allow"}
        if inp is not None:
            allow["updatedInput"] = inp
        if self.name == "deny":
            return {"behavior": "deny", "message": "sp-0012-paid policy: denied"}
        if self.name == "allow-sandboxed":
            # allow, except a call that asks to run outside Claude's own sandbox
            if isinstance(inp, dict) and inp.get("dangerouslyDisableSandbox"):
                return {"behavior": "deny", "message": "sp-0012-paid policy: not outside the sandbox"}
            return allow
        if self.name == "sandboxed-denynet":
            # as allow-sandboxed, and also deny a SandboxNetworkAccess request (Claude's sandbox asking for a host)
            if tool == "SandboxNetworkAccess":
                return {"behavior": "deny", "message": "sp-0012-paid policy: network host not allowed"}
            if isinstance(inp, dict) and inp.get("dangerouslyDisableSandbox"):
                return {"behavior": "deny", "message": "sp-0012-paid policy: not outside the sandbox"}
            return allow
        if self.name == "deny-after-allow":
            if self.seen > 1:
                return {"behavior": "deny", "message": "sp-0012-paid policy: denied after first"}
            return allow
        if self.name.startswith("rule:") and tool == "Bash" and not self.rule_sent:
            program = self.name.split(":", 1)[1]
            allow["updatedPermissions"] = [{
                "type": "addRules",
                "rules": [{"toolName": "Bash", "ruleContent": f"{program} *"}],
                "behavior": "allow",
                "destination": "session",
            }]
            self.rule_sent = True
            return allow
        if self.name == "suggest-session" and not self.rule_sent:
            suggestions = request.get("permission_suggestions") or []
            if suggestions:
                chosen = json.loads(json.dumps(suggestions[0]))
                chosen["destination"] = "session"
                allow["updatedPermissions"] = [chosen]
                self.rule_sent = True
            return allow
        return allow


def check_safe(response):
    for update in response.get("updatedPermissions", []) or []:
        if update.get("destination") not in ALLOWED_DESTINATIONS:
            raise RuntimeError(f"refusing to send a persistent destination: {update.get('destination')!r}")


# ---------------------------------------------------------------- run
def build_argv(args, session_id):
    argv = [
        "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
        "--include-hook-events", "--permission-prompts", "host", "--permission-prompt-tool", "stdio",
        "--strict-mcp-config", "--session-id", session_id,
        "--model", args.model, "--max-budget-usd", str(args.budget),
        "--setting-sources", args.setting_sources,
        "--disallowed-tools", *BASH_PREFIX_DISALLOWED,
    ]
    if args.mode:
        if args.mode in ("bypassPermissions",):
            raise SystemExit("refusing bypassPermissions")
        argv += ["--permission-mode", args.mode]
    if args.settings:
        argv += ["--settings", args.settings]
    if args.allowed_tools:
        argv += ["--allowed-tools", *args.allowed_tools]
    return argv


CLEAN_KEEP = ("PATH", "HOME", "USER", "LOGNAME", "SHELL", "TERM", "LANG", "LC_ALL", "TMPDIR")


def child_env(extra, clean=False):
    """The child's environment: the caller's minus CLAUDE_*, or (clean) only CLEAN_KEEP, so the owner's variables
    never reach the agent's Bash or this capture. `extra` NAME=VALUE items are added last."""
    if clean:
        env = {k: v for k, v in os.environ.items() if k in CLEAN_KEEP}
    else:
        env = {k: v for k, v in os.environ.items() if not k.startswith("CLAUDE_") and k != "CLAUDECODE"}
    for item in extra or []:
        k, v = item.split("=", 1)
        env[k] = v
    return env


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--label", required=True)
    p.add_argument("--cwd", required=True)
    p.add_argument("--prompt", required=True)
    p.add_argument("--policy", default="allow")
    p.add_argument("--model", default="haiku")
    p.add_argument("--budget", type=float, default=0.05)
    p.add_argument("--mode", default=None, help="--permission-mode value (never bypassPermissions)")
    p.add_argument("--setting-sources", default="project,local")
    p.add_argument("--settings", default=None, help="JSON string for --settings")
    p.add_argument("--allowed-tools", nargs="*", default=None)
    p.add_argument("--wrap", default=None, help="command prefix as one string (split on spaces), e.g. 'sandbox-exec -f P -D A=B'")
    p.add_argument("--env", action="append", default=None, help="extra NAME=VALUE for the child")
    p.add_argument("--clean-env", action="store_true", help="child gets only PATH/HOME/USER/... plus --env items")
    p.add_argument("--out", required=True)
    p.add_argument("--ledger", required=True)
    p.add_argument("--timeout", type=int, default=240)
    p.add_argument("--claude", default=os.path.expanduser("~/.local/bin/claude"))
    args = p.parse_args()

    if args.budget > 0.60:
        raise SystemExit("per-run cap is 0.60 (sonnet only if 0.40 cannot fit a case); haiku runs use 0.05")
    spent = ledger_total(args.ledger)
    if spent + args.budget > CAP_TOTAL_USD + 1e-9:
        raise SystemExit(f"ledger refuses: spent {spent:.4f} + cap {args.budget} > {CAP_TOTAL_USD}")
    ledger_id = f"{args.label}@{int(time.time())}"  # unique, so a rerun of a label never hides an earlier cost
    ledger_write(args.ledger, "START", ledger_id, args.budget)

    session_id = str(uuid.uuid4())
    argv = (args.wrap.split() if args.wrap else []) + [args.claude] + build_argv(args, session_id)
    policy = Policy(args.policy)
    t0 = time.monotonic()
    log = open(args.out, "w")
    lock = threading.Lock()

    def record(direction, obj):
        with lock:
            log.write(json.dumps({"t": round(time.monotonic() - t0, 3), "dir": direction, "msg": obj}) + "\n")
            log.flush()

    proc = subprocess.Popen(argv, cwd=args.cwd, env=child_env(args.env, args.clean_env), stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
    err_lines = []
    threading.Thread(target=lambda: err_lines.extend(proc.stderr), daemon=True).start()

    def write(obj):
        record("in", obj)
        proc.stdin.write(json.dumps(obj) + "\n")
        proc.stdin.flush()

    write({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": args.prompt}]}})

    requests, result, deadline = [], None, time.monotonic() + args.timeout
    done = threading.Event()

    def reader():
        nonlocal result
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                msg = json.loads(line)
            except ValueError:
                record("out-raw", line)
                continue
            record("out", msg)
            if msg.get("type") == "control_request" and msg.get("request", {}).get("subtype") == "can_use_tool":
                req = msg["request"]
                requests.append(req)
                response = policy.answer(req)
                check_safe(response)
                write({"type": "control_response", "response": {
                    "subtype": "success", "request_id": msg["request_id"], "response": response}})
            elif msg.get("type") == "result":
                result = msg
                done.set()
                return
        done.set()

    threading.Thread(target=reader, daemon=True).start()
    done.wait(timeout=max(1, deadline - time.monotonic()))
    timed_out = not done.is_set()
    try:
        proc.stdin.close()
    except Exception:
        pass
    try:
        proc.wait(timeout=20)
    except subprocess.TimeoutExpired:
        proc.terminate()  # our own child only
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
    cost = (result or {}).get("total_cost_usd")
    ledger_write(args.ledger, "END", ledger_id, cost if cost is not None else args.budget)
    with open(args.out + ".stderr", "w") as f:
        f.writelines(err_lines)

    print(f"label={args.label} exit={proc.returncode} timed_out={timed_out} requests={len(requests)} "
          f"cost={cost} ledger_total={ledger_total(args.ledger):.4f}")
    for r in requests:
        print("  can_use_tool", r.get("tool_name"), json.dumps(r.get("input"))[:160])
    if result:
        print("  result:", json.dumps({k: result.get(k) for k in (
            "subtype", "is_error", "num_turns", "total_cost_usd", "duration_ms")}))
        print("  permission_denials:", len(result.get("permission_denials") or []))
    if err_lines:
        print("  stderr (first 3):", "".join(err_lines[:3]).strip()[:300])


if __name__ == "__main__":
    main()
