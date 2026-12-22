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
