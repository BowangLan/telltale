# Reuse a temporary panel

Save a chart while you use it. Choose a new file name. The viewer refuses to overwrite an existing file.

```sh
printf '%s\n' '{"rate":12}' '{"rate":18}' |
  telltale chart --format jsonl --field rate --title Throughput --unit /s \
    --theme system --width 420 --save-layout rate.json --close-after 5s

printf '%s\n' '{"rate":33}' '{"rate":21}' |
  telltale layout rate.json --close-after 10s
```

The second invocation starts with an empty chart. Override individual options such as `--title` and `--theme light` for one run. Use `--format text` to clear a field and pipe plain numbers.

The JSON file records view, title, size, theme mode, field, input format, sample count, unit and scale. Review labels and field names for sensitive information before sharing. The file excludes readings, commands, paths to data sources, pin state and dismissal timers. Telltale rejects unknown keys. Use a regular file up to 16 KiB.

## Add the chart to a dashboard

```sh
telltale bind rate.json import
```

This prints a TOML panel for review. Copy it to your config only after checking the command attached to the local source named `import`. The example expects a JSON or JSON Lines source with a numeric `rate` field. Plain layouts need a text source. The dashboard uses its global theme and the source's own schedule. Saved text and table widgets receive the command's output as a reading, so provide a multiline snapshot if you want multiple rows at once.

Binding never reads the local configuration, starts the source or edits files. Telltale validates the source reference when you load the dashboard.
