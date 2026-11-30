// The details pane of the timeline with its own shown issue and history (stories 4.2 and 5.1), and the target of
// "Open in Jira", "Copy issue key" and Cmd+R. Stand-in for Rust. NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn, type StandInClient } from "../issues/bridge-client";
import { openList, type ListOptions } from "../issues/test-driver";
import { selectedRow, viaPalette } from "./test-driver";

const openGantt = async (options: Omit<ListOptions, "stand" | "check" | "wait"> & { stand?: StandInClient } = {}) => {
  const opened = await openList({ ...options, stand: options.stand ?? createStandIn(), wait: "id:view-header", storage: { "gantt.project": "1", ...options.storage } });
  await opened.app.keyboard.press("mod+4");
  await opened.app.waitFor("id:gantt-body");
  await opened.app.waitFor("id:row:100");
  return opened;
};

test("dates belong to the issue that the pane SHOWS: an issue that is not in the timeline has none, and the selected row's are not shown under it", async () => {
  const { app } = await openGantt({ width: 1600, height: 900 });
  await app.press("id:row:120"); // blocked by OPS-31, an issue of another project
  await app.keyboard.press("enter");
  await app.waitFor("id:details:dates");
  expect(app.texts()).toContain("Start Nov 2, due Nov 13");
  await viaPalette(app, "Open the first open blocker");
  await app.waitUntil(() => app.texts().includes("Rotate the staging keys"));
  // The pane shows OPS-31 now. The timeline has no dates for it, and APP-120's dates are not shown under it.
  expect(app.shows("id:details:dates")).toBe(false);
  expect(app.texts()).not.toContain("Start Nov 2, due Nov 13");
  // The row is not in the timeline's rows: the selection stays, no closed row opened, and Rust's sentence says so.
  expect(selectedRow(app)).toBe("120");
  expect(app.shows("id:details:notes")).toBe(true);
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => app.shows("id:details:dates"));
  expect(app.texts()).toContain("Start Nov 2, due Nov 13");
});

test("opening an entry whose row shows selects it, and never opens a closed row or prepares the timeline again", async () => {
  const { app, stand } = await openGantt({ width: 1600, height: 900, storage: { "gantt.closed.1": JSON.stringify(["100"]) } });
  await app.press("id:row:100");
  await app.keyboard.press("enter");
  const prepares = stand.timeline.calls.prepare;
  // APP-120's parent is APP-100 (shown); APP-120 is under the closed row, so it is not in the rows.
  await app.waitFor("id:details:title");
  await viaPalette(app, "Open the first child");
  await app.waitUntil(() => app.texts().includes("Store issues by ID"));
  expect(app.shows("id:row:120")).toBe(false); // the closed row stays closed
  expect(JSON.parse(app.storage()["gantt.closed.1"]!)).toEqual(["100"]);
  expect(stand.timeline.calls.prepare).toBe(prepares); // no trial prepare
  expect(selectedRow(app)).toBe("100");
});

test("a timeline whose pane is closed, and a hidden view, read no relationships and add no history step", async () => {
  const stand = createStandIn();
  const { app } = await openGantt({ stand });
  const reads = () => stand.relationReads.length;
  const before = reads();
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.wait(900); // longer than the 700 ms a step needs to stay shown
  expect(reads()).toBe(before); // the pane is closed: nothing asked
  await app.keyboard.press("mod+1"); // the Issues view
  await app.waitFor("id:view-title");
  const inIssues = reads();
  await app.keyboard.press("mod+4");
  await app.waitFor("id:gantt-body");
  await app.keyboard.press("j");
  await app.wait(900);
  expect(reads()).toBe(inIssues); // the Gantt pane is still closed
  await app.keyboard.press("enter"); // it opens: it catches up ONCE
  await app.waitFor("id:details:title");
  await app.waitUntil(() => reads() > inIssues);
  const caught = reads();
  await app.wait(300);
  expect(reads()).toBe(caught);
  // Leaving for the Issues view stops the timeline's pane: a change while hidden asks nothing.
  await app.keyboard.press("mod+1");
  await app.waitFor("id:view-title");
  const hidden = reads();
  await app.keyboard.press("j"); // the Issues pane follows its own selection: one read for one new issue, none from the Gantt state
  await app.wait(100);
  expect(reads() - hidden).toBeLessThanOrEqual(1);
});

test("`o` and Cmd+Shift+C use the shown issue while the details have the focus, and the selected row otherwise, in both views", async () => {
  const { app, opened, copied } = await openGantt({ width: 1600, height: 900 });
  await app.press("id:row:120");
  await app.keyboard.press("enter"); // the focus goes to the pane
  await app.waitFor("id:details:title");
  await viaPalette(app, "Open the first open blocker"); // the pane shows OPS-31, the selected row is APP-120
  await app.waitUntil(() => app.texts().includes("Rotate the staging keys"));
  await app.keyboard.press("o");
  await app.waitUntil(() => opened.length > 0);
  expect(opened[opened.length - 1]).toContain("OPS-31");
  await app.keyboard.press("mod+shift+c");
  await app.waitUntil(() => copied.length > 0);
  expect(copied[copied.length - 1]).toBe("OPS-31");
  // The pane's own buttons always use the shown issue.
  await app.press("id:details:copy");
  await app.waitUntil(() => copied.length > 1);
  expect(copied[copied.length - 1]).toBe("OPS-31");
  // Esc closes the pane and the focus returns to the rows: the selected row is the target again.
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:details:title"));
  await app.keyboard.press("o");
  await app.waitUntil(() => opened.length > 1);
  expect(opened[opened.length - 1]).toContain("APP-120");
});

test("with the details over the dates, the relationships take j, k, Enter and Esc one step at a time", async () => {
  const { app, opened } = await openGantt({ width: 1000, height: 640 });
  await app.press("id:row:151");
  await app.keyboard.press("enter");
  await app.waitFor("id:details-overlay");
  await app.keyboard.press("r"); // the relationships have the focus: the main context is `relations`
  const selected = selectedRow(app);
  await app.keyboard.press("j"); // moves the cursor in the pane, not the selection of the rows
  expect(selectedRow(app)).toBe(selected);
  await app.keyboard.press("escape"); // leaves the relationships only
  expect(app.shows("id:details-overlay")).toBe(true);
  await app.keyboard.press("j"); // now the rows' own key: the selection moves
  await app.waitUntil(() => selectedRow(app) !== selected);
  await app.keyboard.press("escape"); // closes the pane and returns the focus
  await app.waitUntil(() => !app.shows("id:details-overlay"));
  expect(opened.length).toBe(0);
});

test("the relationships' actions work in the timeline only while its pane is open", async () => {
  const { app } = await openGantt({ width: 1600, height: 900 });
  await app.press("id:row:151");
  await app.keyboard.press("r"); // the pane is closed: nothing happens
  expect(app.shows("id:details:title")).toBe(false);
  await app.keyboard.press("enter");
  await app.waitFor("id:details:title");
  expect(app.shows("id:details:back")).toBe(true); // back and forward are in the pane's header
});
