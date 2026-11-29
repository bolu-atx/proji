import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("two date fields share the name Start date: the configured ID is the one checked", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Start field customfield_10016: passed (Start date)");
  expect(app.texts().some((text) => text.startsWith("Problem "))).toBe(false);
  expectNoToken(app);
});
