// The project timeline on the full local Jira (fixture jira-full.json, made-up data), with the real Rust core and
// the real App.tsx: bars, diamonds, start markers, a warning for start after due, "No dates", the calculated
// bracket of a parent that has no dates, the marker of a child outside its parent's dates, an overdue icon and
// a blocker line with a date conflict. The numbers are worked out by hand ("note" in the fixture). NONE OF THIS
// HAS BEEN RUN.
//
// The fixture's calendar days are `@date+N` days from today (mock_times.py, this Mac's local day), so the bars stay
// near the window the timeline first shows: these tests do not depend on the date.
import { expect, test } from "nsh/test";
import { expectNoToken, openReal, showsText } from "./common";
import { expectRows, ids } from "./full-common";

async function openApp() {
  const app = await openReal();
  await app.waitFor("id:view-title", { timeout: 60000 });
  await app.keyboard.press("mod+4"); // the timeline
  // The projects arrive with the first sync: wait for the button, not just the choose state.
  await app.waitFor("id:choose:project:10001", { timeout: 120000 });
  await app.press("id:choose:project:10001"); // App Platform
  await app.waitFor("id:row:20001", { timeout: 60000 });
  // `shows` and `layout` leave transforms out (nsh-testing `screen.rs`, `LayoutNode`), and the dates move
  // sideways with one. So they look for a bar where it is BEFORE that move, and a bar that a person sees
  // can be past the edge of a narrow window there. A wide window holds both places. Every check stays.
  await app.setViewport(2600, 900);
  await app.waitFor("id:today-line");
  return app;
}

test("the epic APP-3 has no dates: a bracket from its children, and one row for each kind of dates", async () => {
  const app = await openApp();
  expect(showsText(app, "Closed issues older than 90 days are not included")).toBe(true);
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Epic");
  await app.waitFor("id:filter-choices");
  await app.type("id:filter-choices", "Keyboard");
  // The epic and everything below it: APP-3 and its nine children, so 10 issues. The choices arrive
  // from Rust after the keystrokes settle: wait for the row before pressing it.
  await app.waitFor("label:APP-3 Keyboard everywhere, 10 issues", { timeout: 30000 });
  await app.press("label:APP-3 Keyboard everywhere, 10 issues");
  await app.waitUntil(() => !app.shows("id:row:20002"), { timeout: 30000 });
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  const children = ["APP-24", "APP-25", "APP-28", "APP-29", "APP-32", "APP-33", "APP-34", "APP-35", "APP-36"];
  for (const row of ids(children)) expect(app.shows(`id:row:${row}`)).toBe(true);
  expectRows(app, ids(["APP-3", ...children, "APP-2", "APP-4", "APP-22"]), ids(["APP-3", ...children]));
  // APP-3 has no dates of its own: a bracket from the earliest start to the latest due day of its saved descendants
  // (@date-19, the start of APP-25, to @date+21, the due of APP-24). APP-33 (start after due) is ignored.
  expect(app.shows("id:bracket:20003")).toBe(true);
  expect(app.shows("id:bar:20003")).toBe(false);
  expect(app.shows("id:bar:20025") && app.shows("id:bar:20028") && app.shows("id:bar:20029")).toBe(true); // start and due
  expect(app.shows("id:bar:20034")).toBe(true); // one day: start and due are the same day
  expect(app.shows("id:diamond:20024") && app.shows("id:diamond:20036")).toBe(true); // due only
  expect(app.shows("id:start:20035")).toBe(true); // start only
  expect(app.shows("id:invalid:20033")).toBe(true); // start after due: a warning and no bar
  expect(app.shows("id:bar:20033")).toBe(false);
  expect(app.shows("id:nodates:20032")).toBe(true); // both dates are null
  expectNoToken(app);
});

test("a child outside its parent's dates, an overdue issue and a blocker line with a date conflict", async () => {
  const app = await openApp();
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.press("label:Label");
  await app.waitFor("id:filter-choices");
  await app.type("id:filter-choices", "lj-time");
  // The choices arrive from Rust after the keystrokes settle: wait for the row before pressing it.
  await app.waitFor("label:lj-time, 5 issues", { timeout: 30000 });
  await app.press("label:lj-time, 5 issues");
  await app.waitUntil(() => !app.shows("id:row:20003"), { timeout: 30000 });
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  // The five matches (APP-22, 23, 26, 30, 31) and their parents APP-2 and APP-1. The filter does not change ranges.
  const shown = ["APP-1", "APP-2", "APP-22", "APP-23", "APP-26", "APP-30", "APP-31"];
  expectRows(app, [...ids(shown), ...ids(["APP-3", "APP-16"])], ids(shown));
  expect(app.shows("id:bar:20002")).toBe(true); // @date-27 to @date+19
  // APP-30 ends on @date+32 and APP-31 starts on @date-40: both are outside APP-2's own dates.
  expect(app.shows("id:outside:20002")).toBe(true);
  // APP-26 is open and was due on @date-9: it is overdue.
  expect(app.shows("id:overdue:20026")).toBe(true);
  expect(app.shows("id:overdue:20022")).toBe(false);
  // APP-23 (due @date+2) blocks APP-22 (start @date-13): the blocker ends after the blocked issue starts.
  await app.press("id:row:20022");
  await app.keyboard.press("b");
  await app.waitFor("id:line:APP-23:APP-22", { timeout: 30000 });
  expect(app.shows("id:conflict:APP-22")).toBe(true);
  expectNoToken(app);
});
