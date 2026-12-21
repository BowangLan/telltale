# Native panels from scripts

Build the Rust binary with `cargo build --locked`. Put the resulting binary on your path as `telltale`, or pass an absolute path to the session constructor. These clients use the [v1 protocol](../docs/publishing.md) with one private child process by default. A session lasts as long as its owner. Keep it open while awaiting input. The packages are local to this checkout.

## Python 3.10+

Run `python3 -m pip install ./integrations/python` in a virtual environment.

```python
from telltale import Session

with Session() as ui:
    ui.create("rate", "chart", "Import", unit=" records/s")
    for rate in [12, 8, 15]:
        ui.append("rate", rate)
    input("Press Return to dismiss the chart ")
```

## TypeScript on Node.js

From `integrations/typescript`, run `npm ci` and `npm run build`. Import the compiled module from a Node project.

```ts
import { Session } from "./dist/index.js";

const ui = new Session();
try {
  await ui.create("runs", "table", "Choose a run", { choices: ["Base", "Candidate"] });
  await ui.update("runs", "Base\\t128 ms\\nCandidate\\t91 ms");
  for (let i = 0; i < 60; i++) {
    const { choice } = await ui.inspect("runs");
    if (choice !== null) {
      console.log(choice);
      break;
    }
    await new Promise(resolve => setTimeout(resolve, 1000));
  }
} finally {
  await ui.shutdown();
}
```

Use `Session(shared=True)` in Python or `new Session("telltale", true)` in TypeScript to connect to a running `telltale serve` via the CLI relay. Close each panel explicitly when done. The shared server retains disconnected panels until a user dismisses them.

## Smoke tests

From the repository root, set `export TELLTALE_BIN="$PWD/target/debug/telltale"`. Run `python3 integrations/python/test_session.py` and `npm test --prefix integrations/typescript` after installing development dependencies. Both exercise a real Rust child process.
