# Telltale roadmap

**Turn the output of a command, a running job, or an AI agent into a native macOS panel. Keep it for a minute or make it part of your desktop.**

[Available today](#available-today) · [Four workflows](#four-workflows) · [Delivery order](#delivery-order) · [Architecture](#architecture) · [How to contribute](#how-to-contribute)

The [README](README.md) documents current behavior. The milestones below propose a sequence of experiments. Dates and command names may change.

## Available today

Telltale runs shell commands from TOML and displays the results in seven native views. Panels can float across Spaces without taking focus. Settings edits the configuration, and the built-in assistant can use Claude Code or Codex to change it.

| Foundation on `main` | What it enables |
| --- | --- |
| [Command runner](https://github.com/BowangLan/telltale/pull/1) | Poll, run once, or stream. Preserve the final reading on a clean exit and report shell failures. |
| [Shared sources](https://github.com/BowangLan/telltale/pull/2) | Several views can follow one command. A newly opened view gets the latest reading. |
| [Structured readings](https://github.com/BowangLan/telltale/pull/3) | Parse JSON or JSON Lines once per reading and select fields independently. Seven views in the [starter RAM panel](default.toml) share one memory sample. |

## Four workflows

Imagine a developer importing a large dataset. They want to see throughput while writing code, notice retries before the import stalls, keep a useful panel for tomorrow, and ask a coding agent to compare two runs. Each step should build on the last one.

| Direction | First useful experience | Longer-term goal |
| --- | --- | --- |
| **Visual output for the shell** | Pipe a column of numbers into a chart with no setup. | Turn plain text, tables, and structured streams into reusable views from any language. |
| **Developer monitoring** | See a job’s name, recent activity, rate, and failures while working in another app. | Follow concurrent jobs, tests, and local services. Compare runs and jump to the relevant log, trace, or diff. |
| **Desktop customization** | Place a temporary panel beside a saved dashboard. Keep it visible without stealing focus. | Save useful layouts, bind them to repeatable sources, and restore them across displays and workspaces. |
| **Native interfaces for agents** | An agent can publish a preview with the same command a human can run. | Agents can update a live panel, present alternatives, and ask for a choice through a small set of native controls. |

The design goal is a **panel** whose input, layout, and lifetime can change independently. A chart should look and behave the same whether a script, a saved command, or an agent provides the numbers.

## Delivery order

### 1. Open a panel from a pipe

After installing Telltale, a developer should be able to run this proposed command in a fresh shell.

```sh
printf '12\n18\n15\n24\n' | telltale chart --title "Records per second"
```

- Start with charts, text, and one selected JSON Lines field. Reuse the existing theme defaults and rendering code.
- Open a temporary panel without creating a configuration file or launching unrelated dashboard commands. Keep the last reading visible when input ends.
- Give temporary panels their own dismiss and pin controls. A pin keeps the current panel open for the session. Saving a reusable dashboard is a separate action.
- Provide a downloadable macOS build and a documented way to put the CLI on the shell path. Test installation from a clean account.

**Ready when** a developer can see all four points, return to the editor, and dismiss the chart without changing a saved dashboard. An agent must be able to show the same chart with an explicit auto-dismiss delay so its shell can continue. See the [first milestone plan](docs/first-pipe.md) for implementation slices and acceptance tests.

### 2. Follow work across tools

A single import may have several workers. Let them update one panel independently and make it clear which job needs attention.

- Give panels stable IDs and expose create, update, append, inspect, and close operations through a versioned local protocol over a per-user Unix domain socket.
- Distinguish a quiet source, a disconnected publisher, a successful exit, and a failed exit. Show the last activity time. Estimate completion only when a total and enough progress samples are available.
- Add an explicit command wrapper for jobs where the exit code matters. Preserve the child’s exit status and normal terminal output.
- Support compact panels and opt-in alerts for transitions such as a failure or a request for input. Group related jobs by project.

**Ready when** two publishers can update different jobs, one can disconnect, and the other keeps running. A developer can identify the affected job and open its diagnostics without searching terminal tabs.

### 3. Turn a useful view into a workspace

A one-off chart becomes a daily tool when the developer can reuse it with new data.

- Save a panel’s appearance, field selections, and layout. Ask the user to bind a repeatable command or wait for a new publisher when the original pipe is gone.
- Add a source editor with previews, a choice of fields, and a clear indication of which widgets share each source. Preserve hand-written TOML and comments.
- Restore placement when monitors change. Keep panels reachable when a display disappears. Provide keyboard access to show, hide, and rearrange a group.
- Share a layout without bundling readings or credentials. Show any included commands for review before running them.

**Ready when** a user can turn the import panel into a reusable dashboard, restart Telltale, and reconnect it to a new run without replaying yesterday’s work.

### 4. Let scripts and agents build native interfaces

Use the same local operations for a Python script, a TypeScript app, and an agent tool. Choose the first SDK based on the scripts people bring to the pilot.

- Publish thin SDKs and a Model Context Protocol (MCP) adapter. Keep the CLI independently useful.
- Let a publisher describe a bounded set of native components. Start with existing views, then test selectable tables, comparisons, and explicit choices.
- Scope updates to the publisher’s session. Show who created a panel. Return only the user’s explicit response to an interactive request.
- Keep the current config-editing assistant separate from publishing a temporary panel. A publisher can display a proposed command as text. Running it requires a distinct user action.

**Ready when** an agent can show two benchmark runs side by side, ask the user to select one, receive that selection, and close its own panel. A script must be able to repeat the interaction without an AI dependency.

## Architecture

The current [source](src/source.rs) starts a [shell runner](src/runner.rs). The next change is to let a source receive readings from other producers. Keep [sample decoding](src/sample.rs) and [widget rendering](src/widget.rs) shared.

```mermaid
flowchart TD
    A["Saved shell command"] --> D["Source and latest reading"]
    B["Standard input"] --> D
    C["Scripts and agents"] --> P["Local publishing protocol"]
    P --> D
    D --> E["Decode once and select fields"]
    D --> F["Activity and completion state"]
    E --> G["Native widgets"]
    F --> H["Panel status and optional alerts"]
    G --> I["Temporary or saved panel"]
    H --> I
```

The arrows show the intended data flow. Standard input comes first. A local service becomes useful when separate processes need to address the same panel.

| Design question | Working rule |
| --- | --- |
| Who owns the process? | Telltale manages commands it starts. A pipe can tell us when input ends, but only an explicit result or a supervised process can establish job success. |
| What survives a restart? | Save layouts and approved source definitions. Keep transient readings in memory by default. Make any recorded history explicit and removable. |
| What happens under load? | Bound buffers and history. Combine redraws during bursts, preserve terminal events, and expose dropped samples. |
| What may a publisher do? | Send typed data and view descriptions. Keep shell execution, file access, and edits to saved dashboards outside the publishing interface. |
| What stays compatible? | Continue to support inline commands, named TOML sources, and the current seven views. Test old configurations alongside new ones. |

## How we choose what to build next

These reports describe problems that developers have encountered. They give us test cases. Adoption of Telltale still needs to be measured.

| Signal | Experiment | What would justify more work |
| --- | --- | --- |
| [ttyplot](https://github.com/tenox7/ttyplot) accepts live numeric data through a pipe. | Give developers the one-line chart example, then ask them to visualize their own command. | They use it again on a different day without prompting. |
| [rclone users](https://github.com/rclone/rclone-webui-react/issues/172) have struggled to distinguish concurrent transfers. [pytest users](https://github.com/pytest-dev/pytest/issues/12407) want to find long-running tests. | Run three jobs and deliberately stop progress in one. | Users locate the affected job faster than with their usual terminal setup and can tell whether it failed. |
| The existing dashboard has a shared memory source and per-widget settings. | Ask users to save a useful temporary chart, reconnect it after restart, and unplug a display. | They recover the view and understand which data will persist. |
| [Claude Code users](https://github.com/anthropics/claude-code/issues/22619) have requested richer interactive output. [Hyperfine users](https://github.com/sharkdp/hyperfine/issues/607) want reusable baselines. | Compare a previous run with a new one in a native panel beside the editor. | Users can explain the tradeoff, choose a result, and tell which tool receives their choice. |

After the first release, recruit ten developers for a small pilot. A proposed signal to continue is five returning within a week to visualize their own data. Record setup failures, repeat use, and unwanted interruptions through voluntary feedback. If most people stop after the demo, fix the first-use experience before adding more integrations.

## How to contribute

Start with the [first milestone plan](docs/first-pipe.md) or bring a real command and a small, sanitized sample of its output to [Issues](https://github.com/BowangLan/telltale/issues). Describe what you needed to notice and what you did next.

A new workflow can begin as an example. Candidates include [Playwright screenshot review](https://github.com/microsoft/playwright/issues/42393), benchmark comparisons, transfer monitoring, and local service health. Promote a pattern to a built-in feature when multiple workflows need the same behavior.

Cloud synchronization, a plugin marketplace, other desktop platforms, and a full agent orchestrator remain outside the current sequence. Revisit them when a concrete workflow requires them.

When a milestone ships, link its merged work under **Available today**, update the README examples, and review the next milestone against what users actually did.
