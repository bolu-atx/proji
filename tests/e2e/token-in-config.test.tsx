import { expect, test } from "nsh/test";
import { expectNoToken, openChecked, showsText } from "./common";

test("a token in the config file is refused and its value is never shown", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Problem configInvalid: The config file has a problem");
  expect(app.texts()).toContain("About: token / -"); // our own constant, not the spelling in the file
  expect(showsText(app, "must not hold a token")).toBe(true);
  expectNoToken(app);
});
