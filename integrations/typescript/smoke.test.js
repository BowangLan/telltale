import { test } from "node:test";
import assert from "node:assert/strict";
import { Session } from "./dist/index.js";

test("orders concurrent requests and recovers after errors", async () => {
  const ui = new Session(process.env.TELLTALE_BIN);
  try {
    await ui.create("test", "chart", "Rate");
    await Promise.all([ui.append("test", 1), ui.append("test", 2)]);
    await assert.rejects(ui.update("test", "bad"));
    assert.equal((await ui.inspect("test")).readings, 2);
    await ui.close("test");
    await assert.rejects(ui.inspect("test"));
  } finally {
    await ui.shutdown();
  }
});
