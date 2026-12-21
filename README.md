# Telltale

A desktop dashboard for CLI commands, built on [GPUI](https://github.com/zed-industries/gpui). Each widget runs one shell command and shows its output in a built-in view.

```sh
cargo run --release
```

The config lives at `~/.config/telltale/config.toml` (override with `TELLTALE_CONFIG=/path/to/file`). It is created on first run and reloads when saved. A config that fails to parse leaves the dashboard as it was and shows the error at the top of each panel.

| Shortcut | Action |
|---|---|
| ⌘K | Open the assistant: describe a view and `claude` or `codex` writes it into the config |
| ⌘, | Open Settings: theme, colors, assistant, and every panel and widget. Edits are written into the config file, keeping its comments, and apply at once. A panel's **Edit** button opens its page |
| ⌘R | Reload the config |
| ⌘W | Close the focused window |

Drag a panel anywhere on its surface to move it.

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

### Widget keys

| Key | Default | Meaning |
|---|---|---|
| `view` | `"rows"` | One of the views below |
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

Commands that pipe into `awk`, `sed` or `grep` in `stream` mode must flush each line (`fflush()`, `sed -l`, `grep --line-buffered`).

## Development

- On a Mac without Xcode's Metal Toolchain the shaders compile at launch (`runtime_shaders` in `Cargo.toml`). With the toolchain installed (`xcodebuild -downloadComponent MetalToolchain`) that feature can be dropped.
- `cargo test` covers output parsing and the default config.
- `TELLTALE_SNAPSHOT=<dir> cargo run --features snapshot` saves a PNG of every window after 7 seconds and quits. Add `TELLTALE_SNAPSHOT_CHAT=1` to include the assistant.
