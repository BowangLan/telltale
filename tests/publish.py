"""Headless integration check. Build the debug binary first."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time

binary = Path(__file__).resolve().parents[1] / "target/debug/telltale"


def request(conn, op, **fields):
    line = json.dumps(dict(v=1, id="demo", op=op, **fields))
    conn.write((line + "\n").encode())
    return json.loads(conn.readline())


def connect(path):
    sock = socket.socket(socket.AF_UNIX)
    sock.settimeout(5)
    sock.connect(str(path))
    file = sock.makefile("rwb", buffering=0)
    sock.close()
    return file


def check(path):
    with connect(path) as a, connect(path) as b:
        assert request(a, "create", view="chart", title="Import")["ok"]
        assert not request(b, "close")["ok"]
        assert request(b, "create", view="text", title="Import", choices=["A", "B"])["ok"]
        assert request(a, "append", value=5)["ok"]
        assert request(a, "append", value=7)["ok"]
        assert request(a, "inspect")["readings"] == 2
        assert request(b, "inspect")["choice"] is None
        assert not request(a, "update", value="missing")["ok"]
        assert request(a, "close")["ok"]
        assert not request(a, "inspect")["ok"]
        assert request(b, "update", value="hello")["ok"]
        assert request(b, "close")["ok"]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir="/tmp") as root:
        env = dict(os.environ, HOME=root)
        env.pop("DISPLAY", None)
        env.pop("WAYLAND_DISPLAY", None)
        server = subprocess.Popen([binary, "serve"], env=env)
        try:
            path = Path(root) / ".telltale/v1.sock"
            for _ in range(150):
                if path.exists() or server.poll() is not None:
                    break
                time.sleep(.02)
            check(path)
            check(path)
            print("Concurrent sessions, panel isolation, delivery and session reuse passed")
        finally:
            server.terminate()
            server.wait(timeout=5)
