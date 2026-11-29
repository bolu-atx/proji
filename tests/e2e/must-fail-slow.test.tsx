// A slow scenario, for scripts/e2e/check-interrupt.sh: it waits for text that never appears, so
// `nsh test` keeps running until the runner stops it.
import { test } from "nsh/test";
import { openChecked } from "./common";

test("waits for a long time", async () => {
  const app = await openChecked();
  await app.waitFor("text:this text is never drawn", { timeout: 600000 });
}, 700000);
