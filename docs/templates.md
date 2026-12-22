# Built-in templates

Start with the question you need answered. Use `show` to inspect the exact dashboard TOML, including commands and polling intervals. Use `run` to open just that panel. Close the window when you finish. Your saved dashboard stays untouched.

```sh
telltale templates
telltale template show http 5173
telltale template run http 5173
```

## Find the right panel

Append the argument in the second column to `telltale template run`.

| Question | Template and input | Refresh | What to expect |
| --- | --- | --- | --- |
| Who owns port 3000? | `ports` | 5s | Process, PID and TCP port for up to 15 listeners owned by your account. Dual-stack listeners appear once per PID and port. Uses lsof. |
| Did my local app slow down? | `http 3000` | 5s | Status code and a 60-sample latency chart from one curl request per poll. A 503 stays visible. A connection failure shows an error. |
| Which container is using memory? | `docker` | 10s | Up to 12 running containers, with CPU and memory from Docker's active context. |
| Is a model still in memory? | `ollama` | 10s | Up to 10 loaded models, size and CPU/GPU placement from `ollama ps`. |
| What changed while my agent worked? | `git "$PWD"` | 15s | Branch, up to 10 status lines and an overflow count. Supply an absolute path to a trusted checkout. |
| Who needs my review? | `reviews` | 120s | The eight most recently updated open PRs requesting your review across GitHub. |
| Did CI finish? | `actions cli/cli` | 60s | The latest eight runs for OWNER/REPO with branch, workflow, run number and outcome or pending status. |
| How much room do I have left? | `disk` | 60s | Used capacity and available GiB from one `df` reading on your home volume. |
| Do I need a charger? | `battery` | 60s | Power source, charge, state and available estimate from macOS `pmset`. |

## Three workflows to try

**Local development.** Run `telltale template run ports` to find your server. Close that panel and run `telltale template run http 5173` with its actual port. The HTTP panel sends GET requests to the root path of 127.0.0.1, without proxies or redirects, with a four-second timeout. Only use a port where you expect repeated GET requests.

**Code review.** Sign in with `gh auth login` first. Check `reviews` for requests across repositories and `actions OWNER/REPO` for recent workflows. These panels contact GitHub with your existing CLI account. Private names and titles can appear on screen. They never approve reviews or rerun jobs.

**Local AI.** Use `ollama` to see which models are resident. Check `disk` before downloading another one. Removing models or containers stays in the original tool.

Installed tools must be on the app's PATH. If a command works in Terminal but fails from Finder, launch Telltale from that shell or set the command's absolute path in your saved config. Docker and Ollama use the contexts configured in your environment. Connection and command failures retry after the polling interval. Template output can contain private names. Inspect it before screen sharing.

## Keep or customize a panel

In **Settings → Templates**, choose a panel. For Local HTTP, Working tree or GitHub Actions, enter a port, absolute path or repository. Select **Review…** to inspect the exact command and polling interval. **Cancel** leaves your config unchanged. **Add and run** saves the panel, starts polling and opens its settings.

Existing comments and panels are preserved. Telltale reuses a matching shared source. If the same source ID has a different command or schedule, it stops before saving. Edit shared commands under **Sources** and individual commands in the panel settings.

For manual setup, copy the output of `telltale template show NAME [VALUE]` into your [configuration](../README.md#config) after reviewing it. Avoid duplicate source IDs. Loading a saved panel runs its commands, including on future launches. A [layout](layouts.md) stores appearance and field selections for a new stream. A template includes the commands that supply the data.

## Why these workflows

Published tools and community examples show which questions people are trying to answer. They don't establish how frequently Telltale users will ask them. Each bundled recipe is an independent implementation.

| Observed workflow | Telltale adaptation | Boundary |
| --- | --- | --- |
| [Raycast Dev Servers](https://www.raycast.com/tavlean/dev-servers) groups local servers. [xbar Vigil](https://xbarapp.com/docs/plugins/Dev/vigil-check.5m.js.html) surfaces host status. | Find a process and chart the response of a chosen local endpoint. | No killing or restarting services. |
| [xbar Docker plugins](https://xbarapp.com/docs/plugins/Dev/Docker.html) expose running containers and stats. | Make CPU and memory comparable in one table. | Active containers only. |
| [xbar Dev Status](https://xbarapp.com/docs/plugins/Dev.html) tracks repositories. [Übersicht users](https://github.com/alvaropma/ubersicht-widgets) combine system and repository information on the desktop. | Watch a selected working tree alongside resource panels. | The user selects one checkout at a time. |
| [Raycast GitHub Review Requests](https://www.raycast.com/resessh/github-review-requests) separates review queues. [A SwiftBar plugin author](https://github.com/NCRTVTY/swiftbar-plugins) tracks queued, running and failed builds. | Separate the personal review inbox from repository CI. | Build history is per repository. No write operations. |
| [Ollama Bar](https://github.com/fosteev/ollama-bar) tracks loaded models and memory. | Surface resident models during local inference. | No prompt or response text. |
| [Stats](https://github.com/exelban/stats) monitors battery and storage among other metrics. | Add two independent panels to complement the existing CPU and memory examples. | No power or disk management. |

### Verification

Run `cargo test --locked` and `cargo build --locked`, then `python3 tests/templates.py` with Python 3.11+, Git and jq. To capture the gallery on macOS, set `TELLTALE_SNAPSHOT_SETTINGS=templates` alongside `TELLTALE_SNAPSHOT` in a snapshot build. The fixture tests use a disposable Git checkout and local command substitutes. They do not need network access, a GitHub account, Docker, a model or a battery.
