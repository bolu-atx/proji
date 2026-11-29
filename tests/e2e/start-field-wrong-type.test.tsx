import { expect, test } from "nsh/test";
import { expectNoToken, openChecked } from "./common";

test("a start field that is not a date is a problem, and no other field is chosen", async () => {
  const app = await openChecked();
  expect(app.texts()).toContain("Start field customfield_10018: failed (Planned start)");
  expect(app.texts()).toContain("Problem startFieldWrongType: Start date field is not a date");
  expect(app.texts()).toContain("About: start_date_field / -");
  expect(app.texts()).toContain("Project APP: passed (App Platform)");
  expectNoToken(app);
});
