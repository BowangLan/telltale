# Publishing panels

Start `telltale serve` and keep it running. Each `telltale publish` invocation connects to the server over `~/.telltale/v1.sock`. The server creates its directory with mode 0700. One long-lived connection represents one session. For a private child process with no socket, run `telltale serve --stdio` instead. It quits when its input closes.

Send a UTF-8 JSON object per line and read one response before issuing another request. The limit is 64 KiB per line. Every request carries version `1`, an operation, and a panel ID of 1–64 ASCII letters, digits, dots, underscores or hyphens. Replies include `ok` and an `error` string on failure.

```sh
telltale publish <<'JSON'
{"v":1,"op":"create","id":"import","view":"chart","title":"Import rate","unit":" rows/s"}
{"v":1,"op":"append","id":"import","value":35}
{"v":1,"op":"append","id":"import","value":41}
{"v":1,"op":"inspect","id":"import"}
JSON
```

| Operation | Behavior |
| --- | --- |
| `create` | Supply `view` and `title`. Optional fields include `unit`, `max`, `samples` and up to six short string `choices`. |
| `append` | Add a number or string in `value` to the chart or text tail. |
| `update` | Replace content with `value`, clearing previous history. |
| `inspect` | Get status, reading count, pin state, and the zero-based `choice` index. The choice stays null until a person clicks. |
| `close` | Dismiss this session’s panel and release its ID. |

The socket server accepts up to 32 connections and 32 open panels. Disconnection disables choices and leaves the last view visible for manual dismissal. Reconnecting creates a new session. A new session cannot inspect, modify or close the previous session’s panels. Stop the server from its terminal when finished.

The protocol accepts data and a fixed set of native views. It exposes no operation to run commands, read files, or modify dashboard settings. Local clients under the same OS account can create panels. Treat their titles and displayed data as untrusted.

Run `cargo build --locked` and `python3 tests/publish.py` on a host with local Unix sockets to exercise two concurrent clients.

See the [Python and TypeScript clients](../integrations/README.md) for script examples.
