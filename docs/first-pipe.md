# First milestone · A panel from a pipe

[Back to the roadmap](../ROADMAP.md) · [Current behavior](../README.md)

**Status** — The pipe examples are implemented on this branch. The acceptance checks below also cover packaging and macOS behavior.

A developer running a data import should be able to glance at the rate while working in another window. The first version should work with an ordinary shell, with no running Telltale instance, account, or saved dashboard.

## Three examples to ship

### Plot numbers

```sh
printf '12\n18\n15\n24\n' | telltale chart --title "Records per second"
```

Show four samples in order. A fast pipe can finish before the first frame, so keep the history even if rendering skips intermediate frames.

### Follow structured output

```sh
printf '%s\n' '{"rate":12,"retries":0}' '{"rate":8,"retries":2}' |
  telltale chart --format jsonl --field rate --unit " records/s"
```

Show 12 and 8. A malformed record or missing key produces a visible diagnostic. Resume when the next valid reading arrives. Leave gaps out of the numeric series instead of inventing zeroes.

### Keep the last few log lines in sight

```sh
printf 'Preparing files\nUploading\nWaiting for confirmation\n' |
  telltale text --title "Import"
```

Display a bounded tail of the input. A batch of lines must remain readable even when the producer finishes immediately.

## Proposed interaction

| Event | Panel behavior | Shell behavior |
| --- | --- | --- |
| Start with valid arguments | Open one floating panel, show a waiting state, and leave keyboard focus alone. | Read stdin on a worker. Keep diagnostic messages on stderr. |
| Receive data | Render the latest value and retain a bounded history. | Accept a final line without a trailing newline. |
| Reach end of input | Keep the final view visible and label it **Input ended**. If nothing arrived, say **No data received**. | The first version runs in the foreground until dismissal. Document this in help. |
| Pin | Keep the panel visible for this session, even when an optional auto-dismiss timer is set. | Never write the stream or the command line to the saved config. |
| Dismiss | Close only this panel and release its reader. | Exit the viewer promptly, even when the writer is idle. Closing a pipe can signal a broken pipe to its writer. |
| Invalid arguments | Open no window. | Explain the error and return a nonzero status. |

A pipe ending tells us only that the writer closed its output. It gives no reliable exit code for the upstream job. A later supervised command mode can report that result. For a job that must survive a viewer closing, have the job write a log and pipe a separate log reader into Telltale.

## Suggested pull requests

### A. Add a streaming input path

- Dispatch `chart`, `text`, and `--help` before [normal startup](../src/main.rs) creates or loads a dashboard. Launching without a subcommand keeps the current behavior.
- Give [Source](../src/source.rs) a way to accept readings without starting a shell. Route text and JSON Lines through [Sample](../src/sample.rs). Preserve widget-specific field selection.
- Read incrementally. Bound line length, queued data, and history. Keep cancellation independent of the writer producing another line. Report discarded input and preserve the final state.
- Start with `--title`, `--format jsonl`, `--field`, `--unit`, and `--samples` where applicable. Reject incompatible options. Defer tables until record boundaries and column handling are clear.

**Review check** — Run the three examples and test an invalid field, an oversized record, a burst of data, and an idle writer. Feed display text that looks like a command and confirm it stays literal.

### B. Separate temporary panels from saved panels

- Give [panels](../src/panel.rs) a lifetime independent of their TOML index. A temporary panel has no matching Settings entry. Replace config-specific actions with dismiss and pin.
- Keep temporary windows outside the saved-panel reload loop. Reuse visual defaults and positioning rules. Choose a visible location on the active display and provide a way to recover a misplaced panel.
- Keep the default final frame until dismissal. Offer an explicit delay such as `--close-after 10s` for scripts that should finish unattended. Start the timer after the input ends. Pinning overrides the delay.

**Review check** — Open a saved dashboard and two independent pipes. Change the saved config, close one pipe panel, and disconnect a monitor. The other view stays reachable. Verify that temporary panels leave the config byte-for-byte unchanged, including when no config exists yet.

### C. Make the release reproducible

- Run `cargo test --locked` and `cargo test --locked --features snapshot`. Include tests for shared sources, replay, invalid input recovery, and cancellation.
- Verify focus, window placement, dismissal, and keyboard access on macOS. Attach a snapshot and record a short terminal-to-panel demonstration.
- Test the packaged build on a clean macOS account. Confirm the CLI can be found from a new shell and the first pipe starts with no setup.
- Move working examples into the [README](../README.md). Report any differences from this proposal in the [roadmap](../ROADMAP.md).

## Decision after the pilot

Ask each participant to bring one real command. Record what they wanted to notice, when they returned to the terminal, and whether they used Telltale again. If keeping a foreground process open repeatedly blocks their work, prioritize handing panels to a running app. If users mostly want to reuse the same chart tomorrow, bring saved layouts forward. Both paths can reuse the same sample and panel code.
