// The relationships of one issue on the full local Jira (fixture jira-full.json, made-up data): APP-52 has a
// parent and a child, three blockers (open, unknown, done), one issue that it blocks, and one link of every other
// type: Relates (both directions), Duplicate (both directions), Cloners and a custom type, Documents, whose far
// end (WEB-2) is not synced. The test reads them with the real Rust core, follows two links to issues that are
// not saved here and goes back. The numbers are worked out by hand ("note" in the fixture).
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";
import { filterByLabel } from "./full-common";

test("APP-52 shows its parent, child, blockers in the right order, and every other link in its own group", async () => {
  const app = await openAllIssues();
  // The relations fill more than one window: make room so every group draws at once (the pane only
  // builds the rows near the viewport).
  await app.setViewport(1000, 2000);
  await app.waitFor("id:row:20001", { timeout: 120000 });
  // The label lj-rel is on 12 issues, among them the hub APP-52 under APP-2 under APP-1.
  await filterByLabel(app, "lj-rel", 12);
  await app.press("id:row:20052");
  await app.waitFor("id:rel:parents:20002", { timeout: 60000 });
  expect(showsText(app, "APP-1 > APP-2")).toBe(true);
  expect(app.shows("id:rel:children:20060")).toBe(true);

  // Blocked by: the open blocker first, then the one whose state is not known (WEB-4 has the category
  // "undefined", and it is not saved), then the done one. Each says its state in words.
  const order = ["id:rel:blocked-by:20054", "id:rel:blocked-by:40004", "id:rel:blocked-by:20055"];
  for (const entry of order) expect(app.shows(entry)).toBe(true);
  const y = (entry: string) => app.layout(entry)?.y ?? 0;
  expect(y(order[0]!)).toBeLessThan(y(order[1]!));
  expect(y(order[1]!)).toBeLessThan(y(order[2]!));
  expect(app.accessibility("id:rel:blocked-by:20054:state")?.name).toBe("Open");
  expect(app.accessibility("id:rel:blocked-by:40004:state")?.name).toBe("Not known whether it is done");
  expect(app.accessibility("id:rel:blocked-by:20055:state")?.name).toBe("Done");
  // Blocks: APP-53, which is open.
  expect(app.shows("id:rel:blocks:20053")).toBe(true);
  expect(app.accessibility("id:rel:blocks:20053:state")?.name).toBe("Open");

  // Other links, grouped by Jira's name for the direction as seen from APP-52, in alphabetical order. The
  // Relates link has the same words in both directions, so both entries are in one group. The last
  // group draws only once the fresh details answered, so waiting for it waits for all of them.
  await app.waitFor("id:rel:group:links:relates to", { timeout: 60000 });
  const groups = ["clones", "documents", "duplicates", "is duplicated by", "relates to"];
  for (const group of groups) expect(app.shows(`id:rel:group:links:${group}`)).toBe(true);
  const rows = groups.map((group) => y(`id:rel:group:links:${group}`));
  expect([...rows].sort((a, b) => a - b)).toEqual(rows);
  for (const link of ["60026", "60027", "60024", "60025", "60022", "60023"]) expect(app.shows(`id:rel:link:${link}`)).toBe(true);
  // A link type that is not Blocks never shows as a blocker, and a done issue's links show nothing wrong.
  expect(app.shows("id:rel:blocked-by:20056")).toBe(false);
  expect(app.shows("id:rel:blocked-by:20058")).toBe(false);
  expectNoToken(app);
});

test("a link to an issue that is not saved opens it with what the link says, loads its details and goes back", async () => {
  const app = await openAllIssues();
  // Room for the whole pane, as above: the buttons of the pane (the change buttons wrap) leave less of a short window for the links.
  await app.setViewport(1000, 2000);
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await filterByLabel(app, "lj-rel", 12);
  await app.press("id:row:20052");
  await app.waitFor("id:rel:link:60027", { timeout: 60000 });
  const title = () => app.accessibility("id:details:title")?.name;
  // WEB-2 (Documents) is in a project that is not synced. The link names it, so its details are loaded.
  await app.press("id:rel:link:60027");
  await app.waitUntil(() => title() === "Landing page copy", { timeout: 30000 });
  expect(showsText(app, "Not saved here")).toBe(true);
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => title() === "Every kind of link", { timeout: 20000 });
  // The unknown blocker WEB-4 is not saved either, and its state stays unknown.
  await app.waitFor("id:rel:blocked-by:40004", { timeout: 60000 });
  await app.press("id:rel:blocked-by:40004");
  await app.waitUntil(() => title() === "Parked upstream work", { timeout: 30000 });
  expect(showsText(app, "Not saved here")).toBe(true);
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => title() === "Every kind of link", { timeout: 20000 });
  expect(app.texts().join("\n")).not.toContain("@example.test");
  expectNoToken(app);
});
