// The probe refuses to work without both folder variables. ./scripts/verify.sh
// runs this file with PROJI_DATA_DIR and PROJI_CONFIG_DIR unset. The real Rust
// code runs; only the keychain is replaced (open-probe.ts).

import { expect, test } from "nsh/test";
import { openReal } from "./open-probe";

test("without the variables the probe shows an error and disables every action", async () => {
  const { app, keychain } = await openReal();
  await app.waitUntil(() => app.texts().some((t) => t.includes("PROJI_DATA_DIR is not set")));
  expect(app.texts().join("\n")).toContain("never uses the normal folder");
  for (const id of ["save-value", "read-value", "save-token", "check-token", "clean-token"]) {
    expect(app.enabled(`id:${id}`)).toBe(false);
  }
  expect(keychain.state.calls).toEqual([]);
});
