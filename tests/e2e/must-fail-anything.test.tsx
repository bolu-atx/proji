// A test that passes on its own. The must-fail scenarios use it, so that the runner's own checks
// (an unknown request, a leaked token) are what fail the scenario, not this test.
import { expect, test } from "nsh/test";
import { openChecked } from "./common";

test("the check finishes", async () => {
  const app = await openChecked();
  expect(app.texts().length).toBeGreaterThan(0);
});
