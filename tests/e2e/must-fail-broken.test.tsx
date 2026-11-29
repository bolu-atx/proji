// A broken scenario: it expects text that the app never draws. The runner must fail it.
import { expect, test } from "nsh/test";
import { openChecked } from "./common";

test("expects something that is wrong", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("This text is never drawn");
});
