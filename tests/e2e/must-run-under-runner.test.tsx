// Proves that the tests which open the real App.tsx refuse to start outside scripts/e2e/run.sh. It has no
// scenario: run it by hand, with the settings of this folder unset, and it must pass:
//   cd tests/e2e && env -u PROJI_E2E nsh test must-run-under-runner.test.tsx
// (It is safe: the test that it checks fails before it opens anything.) Under run.sh it is not used.
import { expect, test } from "nsh/test";
import { openRealApp } from "./common";

test("openRealApp refuses to start without PROJI_E2E=1", async () => {
  await expect(openRealApp()).rejects.toThrow("must run under scripts/e2e/run.sh");
});
