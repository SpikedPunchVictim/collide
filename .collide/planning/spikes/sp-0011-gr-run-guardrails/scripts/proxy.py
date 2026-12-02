#!/usr/bin/env python3 -I
"""A tiny allow-list HTTP CONNECT proxy (standard library only), for sp-0011-gr Q5. Run with `python3 -I`.

    proxy.py --port-file P --log L --allow api.anthropic.com[,host2,*.suffix] [--seconds 120]

Listens on 127.0.0.1 only, on a random port written to --port-file. For every request it appends one JSON line to
--log: {"t", "kind": "CONNECT"|"HTTP", "host", "port", "decision": "allow"|"refuse", "bytes_up", "bytes_down"}.

Rules, kept simple on purpose:
  * CONNECT host:port to a host on the list: open a TCP connection to exactly that host and port, answer 200, relay
    bytes both ways. Any other host: answer 403 and log `refuse`. The proxy never connects to a host not on the list.
  * A plain-HTTP request (absolute URI) is never forwarded: 403 with a body that says so, logged `refuse`.
  * The proxy does not resolve or connect anything before the list check.
"""
import argparse, json, socket, sys, threading, time

args = None
log_lock = threading.Lock()


def allowed(host):
    host = host.lower().rstrip(".")
    for entry in args.allow:
        if entry.startswith("*."):
            if host.endswith(entry[1:]):
                return True
        elif host == entry:
            return True
    return False


def log(**kw):
    kw["t"] = round(time.time(), 3)
    with log_lock, open(args.log, "a") as f:
        f.write(json.dumps(kw) + "\n")


def relay(a, b, counter, key):
    try:
        while True:
            data = a.recv(65536)
            if not data:
                break
            b.sendall(data)
            counter[key] += len(data)
    except OSError:
        pass
    finally:
        for s in (a, b):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


def handle(client):
    client.settimeout(30)
    try:
        head = b""
        while b"\r\n\r\n" not in head and len(head) < 65536:
            chunk = client.recv(4096)
            if not chunk:
                return
            head += chunk
        first = head.split(b"\r\n", 1)[0].decode("latin1")
        parts = first.split()
        if len(parts) < 2:
            return
        method, target = parts[0], parts[1]
        if method.upper() == "CONNECT":
            host, _, port = target.rpartition(":")
            host = host.strip("[]")
            if not allowed(host):
                client.sendall(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                log(kind="CONNECT", host=host, port=port, decision="refuse")
                return
            upstream = socket.create_connection((host, int(port)), timeout=15)
            client.sendall(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            counter = {"up": 0, "down": 0}
            client.settimeout(None); upstream.settimeout(None)
            t = threading.Thread(target=relay, args=(upstream, client, counter, "down"), daemon=True)
            t.start()
            relay(client, upstream, counter, "up")
            t.join(5)
            log(kind="CONNECT", host=host, port=port, decision="allow", bytes_up=counter["up"], bytes_down=counter["down"])
        else:
            host = target.split("//", 1)[-1].split("/", 1)[0].rsplit(":", 1)[0]
            body = b"plain-HTTP forwarding is not implemented in this proxy\n"
            client.sendall(b"HTTP/1.1 403 Forbidden\r\nContent-Length: %d\r\nConnection: close\r\n\r\n" % len(body) + body)
            log(kind="HTTP", host=host, port="", decision="refuse", method=method)
    except Exception as exc:  # a failed relay must never take the proxy down
        log(kind="error", host="", port="", decision="error", error=repr(exc)[:200])
    finally:
        try:
            client.close()
        except OSError:
            pass


def main():
    global args
    p = argparse.ArgumentParser()
    p.add_argument("--port-file", required=True)
    p.add_argument("--log", required=True)
    p.add_argument("--allow", default="")
    p.add_argument("--seconds", type=float, default=120)
    args = p.parse_args()
    args.allow = [h.strip().lower() for h in args.allow.split(",") if h.strip()]
    srv = socket.socket(); srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", 0)); srv.listen(64)
    open(args.port_file, "w").write(str(srv.getsockname()[1]))
    log(kind="start", host="", port=srv.getsockname()[1], decision="-", allow=args.allow)
    srv.settimeout(1.0)
    end = time.time() + args.seconds
    while time.time() < end:
        try:
            c, _ = srv.accept()
        except socket.timeout:
            continue
        threading.Thread(target=handle, args=(c,), daemon=True).start()


if __name__ == "__main__":
    main()
