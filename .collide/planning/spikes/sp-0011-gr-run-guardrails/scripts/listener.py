#!/usr/bin/env python3 -I
"""Loopback listener for q3/q5: accepts connections on 127.0.0.1:<random port> and closes them. Writes the port to
argv[1] and exits after argv[2] seconds (default 90)."""
import socket, sys, threading, time
s = socket.socket(); s.bind(("127.0.0.1", 0)); s.listen(16)
open(sys.argv[1], "w").write(str(s.getsockname()[1]))
def serve():
    while True:
        try:
            c, _ = s.accept(); c.close()
        except Exception:
            return
threading.Thread(target=serve, daemon=True).start()
time.sleep(float(sys.argv[2]) if len(sys.argv) > 2 else 90)
