# Watch a command

```sh
telltale run --project web --title "Type check" -- npm run typecheck
telltale run --notify --title "Tests" -- cargo test
telltale run --progress /tmp/import-42.json --quiet-after 30s -- python3 import.py
```

Everything after `--` goes directly to the program. The wrapper inherits the terminal streams, waits for the job, and returns its exit code (128 plus the signal number for a signal). The panel runs in a separate process. Closing it does not cancel the job. Fold keeps the first status line visible. Pin keeps the result after the default four-second dismissal. Project names prefix job titles so related windows are identifiable.

A process can be alive without making progress. To monitor work, give each run a fresh local file. Have your program atomically replace it with a small JSON snapshot whenever counters change.

```json
{"completed": 150, "total": 1000, "retries": 3}
```

Use nonnegative integers. Only `completed` is required. The viewer samples files up to 8 KiB about twice per second. A preexisting snapshot is ignored until it changes. Use a regular file in a directory you control. Keep credentials and personally identifiable information out of progress files.

The rate uses two samples with an increasing completed count. Estimates require a total and disappear after a counter reset or a quiet interval (60 seconds by default). A quiet period means no observed forward progress. Only the child exit status signals success or failure. With `--notify`, macOS gets a notification on entry into a quiet period and when the program exits. No terminal output is captured or saved.

## Follow a project in one panel

Use a fresh private directory for each run. The wrappers can run in separate terminals if you give the viewer the same report paths.

```sh
reports=$(mktemp -d)
telltale run --report "$reports/build" -- cargo build &
telltale run --report "$reports/lint" -- cargo clippy &
telltale jobs --project Telltale --job "Build=$reports/build" --job "Lint=$reports/lint"
wait
```

With `--report`, the wrapper writes one local status file instead of opening an individual window. It refuses to overwrite an existing file. Each file keeps only the latest summary, including duration, PID, exit result and optional progress counters. Arguments, program output and environment variables stay out of the report. Delete the files when you finish. Use a different path for `--progress`, which is input from the job.

The viewer follows up to 16 explicitly named reports. It can start before the jobs. A missing heartbeat for five seconds means the wrapper stopped updating. A quiet job still has a heartbeat but its progress counter hasn't advanced. Both differ from a recorded exit. Fold shows the first job. Closing the viewer leaves all programs running.
