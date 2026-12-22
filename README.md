<div align="center">

# Telltale

**A native desktop dashboard for your shell commands.**

Turn output from a private or shared command into a ring, gauge, chart, bar, table or list,<br>
in floating macOS panels. If a shell can print it, Telltale can show it.

[![Rust](https://img.shields.io/badge/rust-2024_edition-orange?logo=rust)](https://www.rust-lang.org)
[![Platform](https://img.shields.io/badge/platform-macOS-lightgrey?logo=apple)](#)
[![Built with GPUI](https://img.shields.io/badge/built_with-GPUI-blue)](https://github.com/zed-industries/gpui)
[![License](https://img.shields.io/badge/license-MIT_OR_Apache--2.0-green)](#license)
[![Stars](https://img.shields.io/github/stars/BowangLan/telltale?style=social)](https://github.com/BowangLan/telltale)

[Quick start](#quick-start) · [Features](#features) · [Config](#config) · [Views](#views-and-the-output-they-expect) · [Examples](#examples) · [Roadmap](ROADMAP.md) · [Development](#development) · [License](#license)

<br>

<img src="docs/screenshots/panel-ram.png" width="280" alt="RAM panel with a gauge, a ring, a usage chart and a process table">
&nbsp;&nbsp;
<img src="docs/screenshots/panel-system.png" width="280" alt="System panel with CPU and network charts, disk usage and uptime">

</div>

## Features

- **Seven built-in views.** `rows`, `table`, `bar`, `ring`, `gauge`, `chart` and `text`. Numbers are parsed leniently, so `68%` and `3.4GB` just work.
- **Any command is a data source.** Poll on an interval, run once, or `stream` a long-running command where every printed line is a new reading.
- **Native and fast.** Built on [GPUI](https://github.com/zed-industries/gpui), Zed's GPU-accelerated UI framework. Panels can float above every Space without taking focus, with desktop blur behind them.
- **One TOML file.** Saved changes apply live. A broken config keeps the last good dashboard on screen and shows the error.
- **Settings window.** <kbd>⌘</kbd><kbd>,</kbd> edits theme, panels and widgets in place, without touching your comments.
- **AI assistant.** <kbd>⌘</kbd><kbd>K</kbd>: describe a view in plain English and `claude` or `codex` writes it into your config.
- **Themeable.** Dark, light or system mode, accent, palette, fonts, corner radius, opacity, and an optional frameless look.

<p align="center">
  <img src="docs/screenshots/assistant.png" width="420" alt="Assistant window with example prompts">
</p>

## Quick start

```sh
git clone https://github.com/BowangLan/telltale.git
cd telltale
cargo run --release
```

On first run Telltale writes a starter config to `~/.config/telltale/config.toml` (set `TELLTALE_CONFIG=/path/to/file` to use another file) and opens a RAM panel and a System panel. Edit the file, or press <kbd>⌘</kbd><kbd>,</kbd>, and the dashboard updates when you save.

For script-controlled windows and explicit choices, see the [local publishing protocol](docs/publishing.md).

### Built-in templates

Use [nine built-in templates](docs/templates.md) to watch local servers, containers, Git changes, review requests, CI runs, Ollama models, disk space and power. Listing and previewing templates runs no commands.

```sh
telltale templates
telltale template show docker
telltale template run disk
```

The last command opens a temporary panel without loading or changing your dashboard. To keep a template, open **Settings → Templates**, select **Review…**, then **Add and run**.

### Temporary panels

With the release binary on your path, pipe one reading per line into a floating window. These commands leave your saved configuration alone.

```sh
printf '12\n18\n15\n24\n' | telltale chart --title "Records per second"
printf '%s\n' '{"rate":12}' '{"rate":8}' | telltale chart --format jsonl --field rate --unit " records/s"
printf 'Preparing\nUploading\nWaiting\n' | telltale text --close-after 10s
```

All seven view names work. Plain text, rows and tables retain a bounded tail. Numeric views accept a new reading per line. A chart keeps the first value of each reading. Use `--samples` to change history, `--width` and `--height` for sizing, or `--help` for options. Invalid UTF-8 and lines over 64 KiB are skipped with diagnostics.

The viewer stays in the foreground after input ends. Pin overrides auto-dismiss for this session. Close releases the pipe and can interrupt its writer. Follow a log file with `tail -f` when the original job must run independently. End of input says nothing about the writer's exit status.

[Save a reusable layout](docs/layouts.md) with `--save-layout FILE`. Feed it a new stream or bind it to a named dashboard source.

[Watch a job](docs/jobs.md) with `telltale run -- PROGRAM` to track its actual exit status while keeping terminal output intact.

### Shortcuts

| Shortcut | Action |
|---|---|
| <kbd>⌘</kbd><kbd>K</kbd> | Open the assistant: describe a view and `claude` or `codex` writes it into the config |
| <kbd>⌘</kbd><kbd>,</kbd> | Open Settings: theme, colors, assistant, and every panel and widget. Edits are written into the config file, keeping its comments, and apply at once. A panel's pencil button opens its page |
| <kbd>⌘</kbd><kbd>R</kbd> | Reload the config |
| <kbd>⌘</kbd><kbd>W</kbd> | Close the focused window |
| <kbd>⌘</kbd><kbd>⌥</kbd><kbd>S</kbd> | Save the current dashboard panel positions in TOML |
| <kbd>⌘</kbd><kbd>⌥</kbd><kbd>R</kbd> | Arrange dashboard panels on the primary display without saving |
| <kbd>⌘</kbd><kbd>H</kbd> | Hide Telltale. Select the app again to show the dashboard |

Drag a panel anywhere on its surface to move it. If a saved position leaves the header off-screen, the panel returns to the primary display. Save positions to keep the new arrangement.

## Config

```toml
[theme]
mode = "dark"                 # dark | light | system (read at launch and on reload)
accent = "#346bf1"            # cursor and selection
opacity = 0.88                # panel background; below 1.0 the desktop blurs through
radius = 8
border = true                 # macOS window frame: rounded corners, hairline border, shadow. false = no frame, corners still rounded
font = ".SystemUIFont"
mono = "Menlo"
palette = ["#2563eb", "#0891b2", "#16a34a"]   # series colors, in order
[theme.colors]                # any of: background raised foreground muted border track hover good warn bad
background = "#000000"

[agent]
default = "claude"            # claude | codex
claude = ["claude", "-p", "--permission-mode", "acceptEdits", "--allowedTools", "Bash"]
codex = ["codex", "exec", "--sandbox", "workspace-write", "--skip-git-repo-check"]

[[panel]]                     # one window per panel
title = "RAM"
width = 280
height = 400                  # omit to fit the content
floating = true               # always on top, on every Space, never takes focus
x = 100                       # screen position; omit to line up from the top right
y = 60
columns = 2                   # layout grid; each widget takes `span` columns

[[panel.widget]]              # belongs to the [[panel]] above it
view = "ring"
command = "echo 42"
```

Unknown keys are errors.

### Shared commands

Declare a named source once to feed several views, even across panels. Inline commands still run independently. For example, the chart and rows below receive the same sample.

```toml
[[source]]
id = "load"
command = "sysctl -n vm.loadavg | awk '{print $2}'"
interval = 5

[[panel]]
title = "Load"

[[panel.widget]]
source = "load"
view = "chart"

[[panel.widget]]
source = "load"
label = "One minute"
```

A source starts with its first widget. Later widgets get the last reading immediately, including for `interval = 0`. Closing the last view releases the runner. Editing the command or schedule replaces the source on reload. Create shared definitions in TOML. In Settings → Sources, inspect linked views and cached readings, or edit the command and schedule. Refresh reads the cache without running a command. Saving a command restarts it for all linked views. In a structured widget, click a sample key to select its field.

Use a unique nonempty `id` and a nonempty `command`. The same interval and stream rules apply to named and inline commands. Put those keys on the source when sharing it. Invalid references, duplicate IDs and mixed inputs reject the reload.

### Structured readings

A named source can publish a JSON object. Set `format = "json"` for one object per poll, or use `format = "jsonl"` with `stream = true` for one object per stdout line. The default is `"text"`. The source parses each reading once. Widgets select a top-level key with `field`.

```toml
[[source]]
id = "sync"
format = "jsonl"
stream = true
command = '''
printf '%s\n' '{"completed":12,"rate":3.5}'
sleep 1
printf '%s\n' '{"completed":17,"rate":5}'
'''

[[panel]]
title = "Sync"

[[panel.widget]]
source = "sync"
field = "completed"
view = "bar"
max = 20

[[panel.widget]]
source = "sync"
field = "rate"
view = "chart"
unit = " records/s"
```

Use a number, boolean, string or flat array of those values. An array becomes one line per item, so the same field can drive a ring and a stacked bar. A missing, null or unsupported value only affects widgets that select it. A malformed object reports an error to all subscribers until the next valid reading. Structured values are display data and never execute as shell commands.

The starter RAM panel uses one memory sample every three seconds for seven widgets. Existing config files stay untouched. See [default.toml](default.toml) for the source and its views.

### Widget keys

| Key | Default | Meaning |
|---|---|---|
| `view` | `"rows"` | One of the views below |
| `source` | | Reference a shared command by ID. Use either `source` or `command` |
| `field` | | Required for structured sources. Select a top-level JSON key |
| `command` | | Run with `/bin/sh -c`. Use `'''…'''` for multi-line commands so backslashes stay literal |
| `interval` | `2` | Seconds between runs. `0` runs once |
| `stream` | `false` | The command keeps running and every line it prints is a new reading (`interval` is ignored) |
| `title` | | Section heading above the widget, with a separator |
| `label` | | Caption (see each view) |
| `span` | `1` | Grid columns to occupy |
| `max` | `100` | Full scale for `bar`, `ring`, `gauge`. For `chart`, omit to auto-scale |
| `unit` | `""` | Appended to displayed values, e.g. `"%"` or `" MB"` |
| `colors` | theme palette | Series colors for this widget |

### Views and the output they expect

Numeric views read numbers leniently (`68%` is 68, `3.4GB` is 3.4). If the output is one line, every number on it is a value. If it is several lines, the first number on each line is a value.

| View | Output | Extra keys |
|---|---|---|
| `rows` | One label-value row per line: `Label<TAB>value` or `Label: value`. A line with no label takes it from `labels` (or `label` when there is one line) | `labels = [..]`, `legend = true` (color swatch per row, matching a `bar`/`ring` with the same order), `delimiter` |
| `table` | One row per line, cells split by tab, else by `delimiter`, else by whitespace (the last column keeps the rest). First column stretches | `columns = ["Name", "Size"]` headings, `delimiter` |
| `bar` | One number, or several for a stacked bar | `label` adds a caption row with the total |
| `ring` | One number, or several for segments. The total shows in the middle | `label` caption below |
| `gauge` | One number. Dial with good, warn and bad zones | `thresholds = [60, 85]` where warn and bad start, `labels = ["Normal", "Warning", "Critical"]`, `label` |
| `chart` | One number per run; keeps a history and plots it | `samples = 60`, `height = 56`, `label` adds a caption row with the latest value |
| `text` | Anything; shown as is in the mono font | |

### Examples

```toml
[[panel.widget]]
view = "ring"
label = "Battery"
unit = "%"
interval = 30
command = "pmset -g batt | grep -o '[0-9]*%' | head -1"

[[panel.widget]]
view = "table"
title = "Largest downloads"
columns = ["File", "Size"]
interval = 60
command = '''
du -sk ~/Downloads/* 2>/dev/null | sort -rn | head -5 | awk -F'\t' '{n=split($2,p,"/"); printf "%s\t%.0f MB\n", p[n], $1/1024}'
'''

[[panel.widget]]
view = "chart"
label = "Ping"
unit = " ms"
stream = true
command = "ping -i 1 1.1.1.1 | awk -F'time=' '/time=/ {print $2+0; fflush()}'"
```

A nonzero shell exit reports an error even when the command printed output. Polling retries on the next interval. A stream stops at EOF and keeps its last reading on success. On failure the widget shows the exit status and the first diagnostic from the beginning of stderr.

Commands that pipe into `awk`, `sed` or `grep` in `stream` mode must flush each line (`fflush()`, `sed -l`, `grep --line-buffered`).

## Development

Requires a recent stable Rust toolchain (edition 2024) and macOS.
See [macOS packaging and installation](docs/packaging.md) for the app bundle and shell setup.


- On a Mac without Xcode's Metal Toolchain the shaders compile at launch (`runtime_shaders` in `Cargo.toml`). With the toolchain installed (`xcodebuild -downloadComponent MetalToolchain`) that feature can be dropped.
- `cargo test` covers command execution, output parsing and configuration. `cargo test --features snapshot` also checks GPUI source sharing and replay.
- `TELLTALE_SNAPSHOT=<dir> cargo run --features snapshot` saves a PNG of every window after 7 seconds and quits. Add `TELLTALE_SNAPSHOT_CHAT=1` to include the assistant.

## Contributing

Issues and pull requests are welcome. Before you open a PR:

1. Run `cargo test`.
2. If you changed anything visual, attach a snapshot (see [Development](#development)).
3. If you added a config key, document it in this README and in `default.toml`.

Unless you say otherwise, any contribution you submit is dual-licensed as below, with no additional terms.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.

<div align="center">
<br>
<sub>If Telltale is useful to you, a ⭐ helps others find it.</sub>
</div>
