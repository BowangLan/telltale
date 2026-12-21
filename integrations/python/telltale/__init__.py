"""Telltale v1 client. Each context manager owns one isolated session."""

import json
import subprocess
from threading import Lock


class PanelError(RuntimeError):
    """A panel request failed or the viewer closed."""


class Session:
    def __init__(self, binary: str = "telltale", *, shared: bool = False):
        args = ["publish"] if shared else ["serve", "--stdio"]
        self._child = subprocess.Popen(
            [binary, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE
        )
        self._lock = Lock()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.shutdown()

    def shutdown(self):
        with self._lock:
            try:
                self._child.stdin.close()
            except BrokenPipeError:
                pass
            try:
                self._child.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self._child.kill()
                self._child.wait()
            self._child.stdout.close()

    def _request(self, op: str, panel: str, **payload) -> dict:
        message = dict(payload, v=1, id=panel, op=op)
        encoded = json.dumps(message, ensure_ascii=False, allow_nan=False).encode()
        if len(encoded) > 65536:
            raise ValueError("Request exceeds 64 KiB")
        with self._lock:
            if self._child.stdin.closed:
                raise PanelError("Session closed")
            try:
                self._child.stdin.write(encoded + b"\n")
                self._child.stdin.flush()
                line = self._child.stdout.readline()
            except BrokenPipeError as exc:
                raise PanelError("Viewer disconnected") from exc
        if not line:
            raise PanelError("Viewer disconnected")
        reply = json.loads(line)
        if not reply["ok"]:
            raise PanelError(reply["error"])
        return reply

    def create(self, panel: str, view: str, title: str, **options) -> dict:
        return self._request("create", panel, view=view, title=title, **options)

    def append(self, panel: str, value: str | float) -> dict:
        return self._request("append", panel, value=value)

    def update(self, panel: str, value: str | float) -> dict:
        return self._request("update", panel, value=value)

    def inspect(self, panel: str) -> dict:
        return self._request("inspect", panel)

    def close(self, panel: str) -> dict:
        return self._request("close", panel)
