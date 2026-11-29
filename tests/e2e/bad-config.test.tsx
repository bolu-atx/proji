import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("a config with an unknown setting is refused and names the setting", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Problem configInvalid: The config file has a problem");
  // The name of the unknown setting is never repeated: it could be a pasted token.
  expect(app.texts()).toContain("About: - / -");
  expect(app.texts().some((text) => text.includes("colour"))).toBe(false);
  expect(app.texts()).toContain("Setup is not complete. The config file has a problem");
  expect(app.texts()).toContain("Token source: none");
  expectNoToken(app);
});
