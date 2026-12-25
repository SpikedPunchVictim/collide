#!/usr/bin/python3
"""Fake ACP child: replays a recorded JSON-RPC conversation as an ACP agent (ts-0086-tm).

    fake_acp.py <recording.jsonl> [more words]

It ignores the words after the recording, so it can stand in for an agent under any launch line. The recording is a
JSON Lines file. A blank line, and a line that starts with `#`, are skipped. Every other line is one step, run in order:

    {"say": {...}}          write the object to stdout as one line of JSON-RPC
    {"say_text": "..."}     write the text to stdout as one line that is not JSON
    {"stderr": "..."}       write the text to stderr as one line
    {"expect": {...}}       read one line of stdin and check it holds this JSON (see below)
    {"expect": {...}, "as": "name"}
                            the same; when the line is a request (it has a `method` and an `id`), remember its `id`
                            under the name, and the whole line under it too (`write_message`, `tools_call`)
    {"wait_eof": true}      read stdin until it closes
    {"wait_file": "name"}   wait until a file of that name is in the working folder (the child's own folder; a test
                            makes the file when it wants the child to go on), for 30 seconds; with
                            `"within": SECONDS` for that long instead
    {"sleep": SECONDS}      do nothing for that long
    {"write_message": "name", "to": "file"}
                            write the line an `expect ... as name` remembered into the file, as JSON (ts-0208-dx)
    {"dump_launch": "file"} write the words after the recording, the whole environment and the working folder into
                            the file, as JSON (ts-0208-dx)
    {"write_pid": "file"}   write this process's id into the file (ts-0208-dx)
    {"listen": "file"}      open a listening TCP socket on 127.0.0.1, any port, keep it open and write the port into
                            the file (ts-0208-dx)
    {"tools_call": {"name": "query", "arguments": {...}}, "from": "name"}
                            call a tool of the endpoint the remembered `session/new` names: post `tools/call` to the
                            first of its `mcpServers` with its headers, and write the call and its result into the
                            stream as `session/update` `tool_call` and `tool_call_update` (ts-0208-dx)
    {"write_file": {"folder_of": "name", "name": "probe.txt", "text": "..."}}
                            do what an agent with a write tool does when it is asked to write a file in a folder: the
                            folder is the one the text of the remembered `session/prompt` names as `folder `/path``;
                            write a `tool_call` of kind `edit`, make the file there, then write a `tool_call_update`
                            that says `completed`. With `"silent": true` it makes the file and writes neither (an
                            agent whose tool call the stream does not show) (ts-0209-kb)
    {"run_command": {"argv": ["true"]}}
                            do what an agent with a shell tool does: write a `tool_call` of kind `execute`, run the
                            command, then write a `tool_call_update` that says `completed` (ts-0209-kb)
    {"exit": N}             exit with code N now
    {"signal": N}           end this process with signal N now, as a child that was killed ends

`{"$id": "name"}` anywhere inside a later `say` or `expect` is replaced by the id remembered under the name, so a
recording can answer a request whatever id the host gave it (an ACP client numbers its own requests). The agent's own
ids, such as a permission request's, are written in the recording as they are. `{"$cwd": "sub/path"}` is replaced by
the working folder and that path below it: a path in a request that a test has made a file or a link at (ts-0208-dx).

`expect` is a subset match: every key in the expected object must be in the line, with a value that matches, and the
line may hold more. A list matches a list of the same length, element by element. Exit codes:

    95  a `wait_file` whose file did not come in time
    96  a step the child does not know, or a recording line that is not JSON
    97  a line that did not match, or is not JSON: the wanted object and the line are on stderr
    98  stdin closed while an `expect` waited
    99  an `$id` that was never remembered
    94  a `write_file` whose remembered prompt names no folder to write in

After the last step the child waits for stdin to close and exits 0, as an ACP agent does when its client goes away
while it is idle (S7, measured).
"""

import json
import os
import re
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request

# Windows' python would write "\r\n" for "\n", and in a code page of its own.
for _stream in (sys.stdin, sys.stdout, sys.stderr):
    _stream.reconfigure(encoding="utf-8", newline="\n")

FILE_WAIT_SECONDS = 30
EXIT_FILE_NEVER = 95
EXIT_STEP_UNKNOWN = 96
EXIT_MISMATCH = 97
EXIT_STDIN_CLOSED = 98
EXIT_ID_UNKNOWN = 99
EXIT_NO_FOLDER = 94


def stop(code, message):
    sys.stdout.flush()
    sys.stderr.write("fake acp: %s\n" % message)
    sys.stderr.flush()
    sys.exit(code)


def matches(want, got):
    if isinstance(want, dict):
        return isinstance(got, dict) and all(k in got and matches(v, got[k]) for k, v in want.items())
    if isinstance(want, list):
        return isinstance(got, list) and len(want) == len(got) and all(matches(w, g) for w, g in zip(want, got))
    return want == got


def steps_of(path):
    with open(path) as recording:
        for number, line in enumerate(recording, 1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            try:
                yield number, json.loads(line)
            except ValueError:
                stop(EXIT_STEP_UNKNOWN, "step %d is not JSON: %s" % (number, line))


def write_line(stream, text):
    stream.write(text + "\n")
    stream.flush()


def compact(value):
    return json.dumps(value, separators=(",", ":"))


def resolve(number, value, ids):
    """`value` with every `{"$id": name}` replaced by the id remembered under the name, and every `{"$cwd": path}` by
    the path below the working folder."""
    if isinstance(value, dict):
        if list(value.keys()) == ["$cwd"]:
            return os.getcwd() + "/" + value["$cwd"]
        if list(value.keys()) == ["$id"]:
            if value["$id"] not in ids:
                stop(EXIT_ID_UNKNOWN, "step %d uses the id %s, which no `as` remembered" % (number, value["$id"]))
            return ids[value["$id"]]
        return {k: resolve(number, v, ids) for k, v in value.items()}
    if isinstance(value, list):
        return [resolve(number, v, ids) for v in value]
    return value


def expect(number, step, ids, messages):
    want = resolve(number, step["expect"], ids)
    line = sys.stdin.readline()
    if not line:
        stop(EXIT_STDIN_CLOSED, "stdin closed at step %d, which expects %s" % (number, compact(want)))
    try:
        got = json.loads(line)
    except ValueError:
        stop(
            EXIT_MISMATCH,
            "step %d expects %s, got a line that is not JSON: %s" % (number, compact(want), line.strip()),
        )
    if not matches(want, got):
        stop(EXIT_MISMATCH, "step %d expects %s, got %s" % (number, compact(want), compact(got)))
    if "as" in step and isinstance(got, dict) and "method" in got and "id" in got:
        ids[step["as"]] = got["id"]
        messages[step["as"]] = got


def wait_file(number, step):
    name = step["wait_file"]
    until = time.time() + step.get("within", FILE_WAIT_SECONDS)
    while not os.path.exists(name):
        if time.time() >= until:
            stop(EXIT_FILE_NEVER, "step %d waited for the file %s, which did not come" % (number, name))
        time.sleep(0.02)


LISTENERS = []


def remembered(number, step, key, messages):
    name = step[key]
    if name not in messages:
        stop(EXIT_ID_UNKNOWN, "step %d uses the message %s, which no `as` remembered" % (number, name))
    return messages[name]


def tools_call(number, step, messages):
    """Posts the call to the first server of the remembered `session/new` and writes what came back as a tool call."""
    server = remembered(number, step, "from", messages)["params"]["mcpServers"][0]
    call = step["tools_call"]
    call_id = "call-endpoint-%d" % number
    update = {"sessionId": "ses-stand-in-1", "toolCallId": call_id}
    write_line(sys.stdout, compact({"jsonrpc": "2.0", "method": "session/update", "params": {
        "sessionId": "ses-stand-in-1",
        "update": dict(update, sessionUpdate="tool_call", title="collide: " + call["name"], kind="other",
                       status="pending")}}))
    body = json.dumps({"jsonrpc": "2.0", "id": number, "method": "tools/call",
                       "params": {"name": call["name"], "arguments": call.get("arguments", {})}}).encode()
    headers = {header["name"]: header["value"] for header in server.get("headers", [])}
    headers["Content-Type"] = "application/json"
    request = urllib.request.Request(server["url"], data=body, headers=headers, method="POST")
    try:
        with urllib.request.urlopen(request, timeout=60) as answer:
            reply = json.load(answer)
    except urllib.error.HTTPError as error:
        reply = {"error": {"message": "HTTP %d" % error.code}}
    result = reply.get("result") or {"content": [{"type": "text", "text": json.dumps(reply.get("error"))}],
                                      "isError": True}
    text = "".join(part.get("text", "") for part in result.get("content", []))
    write_line(sys.stdout, compact({"jsonrpc": "2.0", "method": "session/update", "params": {
        "sessionId": "ses-stand-in-1",
        "update": dict(update, sessionUpdate="tool_call_update",
                       status="failed" if result.get("isError") else "completed",
                       content=[{"type": "content", "content": {"type": "text", "text": text}}])}}))


def say_update(update):
    write_line(sys.stdout, compact({"jsonrpc": "2.0", "method": "session/update", "params": {
        "sessionId": "ses-stand-in-1", "update": update}}))


def announce(call_id, title, kind):
    say_update({"sessionUpdate": "tool_call", "toolCallId": call_id, "title": title, "kind": kind,
                "status": "pending"})


def complete(call_id):
    say_update({"sessionUpdate": "tool_call_update", "toolCallId": call_id, "status": "completed"})


def write_file(number, step, messages):
    """Writes the file the way an agent with a write tool does (ts-0209-kb)."""
    spec = step["write_file"]
    prompt = remembered(number, spec, "folder_of", messages)
    text = "".join(part.get("text", "") for part in prompt["params"]["prompt"])
    found = re.search(r"folder `([^`]+)`", text)
    if not found:
        stop(EXIT_NO_FOLDER, "step %d: the prompt names no folder to write in" % number)
    call_id = "call-write-%d" % number
    if not spec.get("silent"):
        announce(call_id, "write " + spec["name"], "edit")
    with open(os.path.join(found.group(1), spec["name"]), "w") as out:
        out.write(spec.get("text", ""))
    if not spec.get("silent"):
        complete(call_id)


def run_command(number, step):
    """Runs the command the way an agent with a shell tool does (ts-0209-kb)."""
    call_id = "call-run-%d" % number
    announce(call_id, "bash", "execute")
    subprocess.run(step["run_command"]["argv"], check=False)
    complete(call_id)


def main():
    ids = {}
    messages = {}
    for number, step in steps_of(sys.argv[1]):
        if not isinstance(step, dict):
            stop(EXIT_STEP_UNKNOWN, "step %d is not a step: %s" % (number, compact(step)))
        if "say" in step:
            write_line(sys.stdout, compact(resolve(number, step["say"], ids)))
        elif "say_text" in step:
            write_line(sys.stdout, step["say_text"])
        elif "stderr" in step:
            write_line(sys.stderr, step["stderr"])
        elif "expect" in step:
            expect(number, step, ids, messages)
        elif "write_message" in step:
            with open(step["to"], "w") as out:
                json.dump(remembered(number, step, "write_message", messages), out)
        elif "dump_launch" in step:
            with open(step["dump_launch"], "w") as out:
                json.dump({"argv": sys.argv[2:], "env": dict(os.environ), "cwd": os.getcwd()}, out)
        elif "write_pid" in step:
            with open(step["write_pid"], "w") as out:
                out.write(str(os.getpid()))
        elif "listen" in step:
            listener = socket.socket()
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            LISTENERS.append(listener)
            with open(step["listen"], "w") as out:
                out.write(str(listener.getsockname()[1]))
        elif "tools_call" in step:
            tools_call(number, step, messages)
        elif "write_file" in step:
            write_file(number, step, messages)
        elif "run_command" in step:
            run_command(number, step)
        elif "wait_eof" in step:
            sys.stdin.read()
        elif "wait_file" in step:
            wait_file(number, step)
        elif "sleep" in step:
            time.sleep(step["sleep"])
        elif "exit" in step:
            sys.stdout.flush()
            sys.exit(step["exit"])
        elif "signal" in step:
            sys.stdout.flush()
            sys.stderr.flush()
            os.kill(os.getpid(), step["signal"])
            time.sleep(60)
        else:
            stop(EXIT_STEP_UNKNOWN, "step %d is not a step: %s" % (number, compact(step)))
    sys.stdin.read()


main()
