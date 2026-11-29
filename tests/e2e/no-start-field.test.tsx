import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("without a start field the check passes and shows no start field", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Connected to mock.example.test as E2E Tester. 1 project checked.");
  expect(app.texts().some((text) => text.startsWith("Start field"))).toBe(false);
  expectNoToken(app);
});
