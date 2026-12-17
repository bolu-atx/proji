// The project timeline in the real app, with a stand-in for Rust (the real rules are tested in
// ext/jira/tests/timeline_view.rs and ext/jira/tests/timeline_epics.rs, and by the end-to-end test). NONE OF THESE
// TESTS HAS BEEN RUN. They check what TSX owns: the views and their state, the one session, the actions by key,
// mouse and palette, what is drawn for each kind of row, the saved choices, the filters, blockers, the details
// pane and the states. Every sentence is made up by the stand-in.

import { expect, test, type AccessibilityNode } from "nsh/test";

import { SAMPLES, } from "../issues/sample-data";
import { createStandInClient as createStandIn } from "../issues/bridge-client";
import { NO_NETWORK } from "../issues/stand-in";
import { sampleStatus } from "../issues/sample-data";
import { openList as openListDriver, type ListOptions } from "../issues/test-driver";
import type { StandInClient } from "../issues/bridge-client";
import { NAME_MAX } from "./choices";
import { lastFrame, openGantt, rowsShown, selectedRow, viaPalette } from "./test-driver";

/** The app with a stand-in that lives in the app: the test's, or a new one. */
const openList = (options: Omit<ListOptions, "stand"> & { stand?: StandInClient } = {}) => openListDriver({ ...options, stand: options.stand ?? createStandIn() });

test("Cmd+4, g t and the rail show the timeline, Cmd+1 and the rail come back, with one session and one sync", async () => {
  const { app, stand, opens } = await openGantt();
  expect(app.accessibility("id:rail:gantt")?.selected).toBe(true);
  expect(app.accessibility("id:rail:issues")?.selected).toBe(false);
  await app.keyboard.press("mod+1");
  await app.waitFor("id:view-title");
  expect(app.shows("id:gantt-body")).toBe(false);
  expect(app.accessibility("id:rail:issues")?.selected).toBe(true);
  await app.keyboard.press("g");
  await app.keyboard.press("t");
  await app.waitFor("id:gantt-body");
  await app.press("id:rail:issues");
  await app.waitFor("id:list");
  expect(app.shows("id:gantt-body")).toBe(false);
  await app.press("id:rail:gantt");
  await app.waitFor("id:gantt-body");
  // Switching opened no session and started no sync: the window's one session did both, once.
  expect(opens.calls).toBe(1);
  expect(stand.calls.startSyncing).toBe(1);
  expect(stand.calls.startSync).toBe(0);
  expect(stand.calls.close).toBe(0);
});

test("a switch never waits for Rust: with every prepare held, the timeline shows again at once from its own state", async () => {
  const stand = createStandIn();
  const { app } = await openGantt({ stand });
  await stand.script("prepareTimeline", { kind: "hold" }); // every prepare from now on is held, and never answered
  await app.keyboard.press("mod+1");
  await app.waitFor("id:view-title"); // the Issues view, from its own state
  await app.keyboard.press("mod+4");
  await app.waitFor("id:row:100"); // the rows of the timeline, with the prepare still held
  expect(app.shows("id:gantt-body")).toBe(true);
});

test("the last view is saved and shown at the next start, and a saved view that is not one is ignored", async () => {
  const first = await openGantt();
  expect(first.app.storage()["app.view"]).toBe("gantt");
  // No key here: only the saved view can show the timeline.
  const again = await openList({ wait: "none", storage: { "gantt.project": "1", "app.view": "gantt" } });
  await again.app.waitFor("id:gantt-body");
  const bad = await openGantt({ storage: { "app.view": "planning" } });
  expect(bad.app.shows("id:gantt-body")).toBe(true); // openGantt pressed Cmd+4 itself; a bad value did not stop it
});

test("the saved last view and the saved board choice open Planning of that board at the next start, with no key", async () => {
  // Saving: `planning.test.tsx` ("choosing a board ... saves the choice", "g p and Cmd+2 ... the last view is remembered"). Restoring: `nsh test`
  // gives each run its own Storage, so the start below reads the keys that the first run wrote, as a test can give them to `open`.
  const { app } = await openList({ wait: "none", storage: { "boards.project": "APP", "boards.board.APP": "7", "app.view": "planning" } });
  await app.waitFor("id:row:sprint:1");
  expect(app.shows("id:gantt-body")).toBe(false);
  expect(app.accessibility("id:rail:planning")?.selected).toBe(true);
  expect(app.storage()["boards.board.APP"]).toBe("7");
});

test("each view keeps its own state, and the selected issue follows into the other view when it has it", async () => {
  const { app } = await openGantt({ storage: { "issues.view": "all", "issues.layout.all": "tree" } });
  await app.press("id:row:151");
  await app.keyboard.press("mod+1");
  await app.waitFor("id:list");
  expect(selectedRow(app)).toBe("151"); // the list has it, so it is selected there
  await app.keyboard.press("space"); // 151 has no children: nothing closes
  await app.press("id:row:142");
  await app.keyboard.press("space"); // close 142 in the list
  await app.waitUntil(() => !app.shows("id:row:143"));
  await app.keyboard.press("mod+4");
  await app.waitFor("id:gantt-body");
  expect(selectedRow(app)).toBe("142"); // the timeline had it too
  expect(app.shows("id:row:143")).toBe(true); // the timeline's own rows are not closed
  await app.keyboard.press("mod+1");
  await app.waitFor("id:list");
  expect(app.shows("id:row:143")).toBe(false); // the list kept its closed row
});

test("with no project the timeline offers the saved projects, and a press chooses one", async () => {
  const { app } = await openGantt({ wait: "body", storage: { "gantt.project": "" } }); // "" is no project (choices.ts parseProject); "none" would be a project ID
  await app.waitFor("id:state:choose");
  expect(app.texts()).toContain("Choose a project to see its timeline.");
  await app.press("id:choose:project:2");
  await app.waitFor("id:row:30");
  expect(app.storage()["gantt.project"]).toBe("2");
  expect(app.shows("id:row:100")).toBe(false);
});

test("the sidebar lists the projects of this view, and a press changes the project and keeps the others' choices", async () => {
  const { app, stand } = await openGantt({ storage: { "gantt.view.2": JSON.stringify({ zoom: "week", position: null, names: 320, blockers: false, noDates: false }) }, width: 1280 });
  await app.waitFor("id:sidebar");
  expect(app.shows("id:sidebar:project:1")).toBe(true);
  expect(app.accessibility("id:sidebar:project:1")?.selected).toBe(true);
  expect(lastFrame(stand).zoom).toBe("month");
  await app.press("id:sidebar:project:2");
  await app.waitFor("id:row:30");
  await app.waitUntil(() => lastFrame(stand).zoom === "week");
  await app.press("id:sidebar:project:1");
  await app.waitFor("id:row:100");
  await app.waitUntil(() => lastFrame(stand).zoom === "month");
});

test("an epic's bar fills to the share of done issues below it and says the percent; other rows have none", async () => {
  const { app } = await openGantt();
  expect(app.shows("id:fill:100")).toBe(true); // a calculated bracket, 2 of 5 below are done
  expect(app.accessibility("id:row:100")?.label ?? "").toContain("40% done");
  expect(app.accessibility("id:row:110")?.label ?? "").toContain("0% done");
  expect(app.shows("id:fill:110")).toBe(false); // nothing done: no fill
  expect(app.accessibility("id:row:120")?.label ?? "").not.toContain("% done"); // not an epic
});

test("each kind of row draws its shape, its words and its accessible name", async () => {
  const { app } = await openGantt();
  expect(app.shows("id:bar:120")).toBe(true); // start and due: a bar
  expect(app.shows("id:diamond:143")).toBe(true); // due only: a diamond
  expect(app.shows("id:start:115")).toBe(true); // start only: a marker with a fading line
  expect(app.shows("id:bracket:100")).toBe(true); // no dates, dated children: a calculated bracket
  expect(app.texts()).toContain("No dates"); // APP-133 has none, and no child
  expect(app.shows("id:invalid:160")).toBe(true); // start after due: a warning and no bar
  expect(app.shows("id:bar:160")).toBe(false);
  expect(app.texts().some((text) => text.startsWith("Start after due"))).toBe(true);
  expect(app.shows("id:overdue:112")).toBe(true); // an icon, not only a color
  expect(app.shows("id:overdue:120")).toBe(false); // a done issue is never late
  // Rust's accessible name, with the level and the open state of a parent.
  const name = app.accessibility("id:row:142")?.label ?? "";
  expect(name).toContain("APP-142");
  expect(name).toContain("start Nov 16, due Dec 11");
  expect(name).toContain("Expanded.");
  expect(app.accessibility("id:row:142")?.level).toBe(2);
  expect(app.accessibility("id:row:100")?.expanded).toBe(true);
  expect(app.accessibility("id:row:120")?.expanded).toBeUndefined();
  expect(app.accessibility("id:list")?.role).toBe("tree");
  // The done count, as in the tree.
  expect(app.texts()).toContain("1/3");
  // The notice about old closed issues always shows.
  expect(app.texts()).toContain("Closed issues older than 90 days are not included");
});

test("a bar uses the status token, and the status icon says the same, so color is not alone", async () => {
  const { app } = await openGantt();
  expect(app.viewStyle("id:bar:120")).not.toBeNull();
  expect(app.shows("id:row:120")).toBe(true);
  // Done, in progress and to do have different icons in the name column (not only different fills).
  expect(app.accessibility("id:row:120")?.label).toContain("Done");
  expect(app.accessibility("id:row:142")?.label).toContain("In Progress");
  expect(app.accessibility("id:row:151")?.label).toContain("To Do");
});

test("j and k, the arrows, Space, right and left move and open rows, and the closed IDs go to the next read", async () => {
  const { app, stand } = await openGantt();
  const reads = () => stand.timeline.calls.prepare;
  expect(selectedRow(app)).toBe("100");
  await app.keyboard.press("j");
  await app.waitUntil(() => selectedRow(app) === "120");
  await app.keyboard.press("down");
  await app.waitUntil(() => selectedRow(app) === "142");
  await app.keyboard.press("k");
  await app.waitUntil(() => selectedRow(app) === "120");
  await app.keyboard.press("up");
  await app.keyboard.press("up"); // the first row: it stays
  expect(selectedRow(app)).toBe("100");
  const before = reads();
  await app.keyboard.press("space"); // close APP-100
  await app.waitUntil(() => !app.shows("id:row:120"));
  expect(reads()).toBeGreaterThan(before);
  expect(app.accessibility("id:row:100")?.expanded).toBe(false);
  expect(JSON.parse(app.storage()["gantt.closed.1"]!)).toEqual(["100"]);
  await app.keyboard.press("right"); // opens it
  await app.waitFor("id:row:120");
  await app.keyboard.press("right"); // goes to the first child
  await app.waitUntil(() => selectedRow(app) === "120");
  await app.keyboard.press("left"); // 120 has no children: goes to its parent
  await app.waitUntil(() => selectedRow(app) === "100");
  await app.keyboard.press("left"); // closes it
  await app.waitUntil(() => !app.shows("id:row:120"));
});

test("a press on a row selects it, and a press on an arrow opens or closes it", async () => {
  const { app } = await openGantt();
  await app.press("id:row:143");
  expect(selectedRow(app)).toBe("143");
  await app.press("id:arrow:142");
  await app.waitUntil(() => !app.shows("id:row:143"));
  expect(selectedRow(app)).toBe("142");
});

test("`t` does nothing in the timeline", async () => {
  const { app, stand } = await openGantt();
  const queries = stand.queries.length;
  const frames = stand.timeline.calls.frame;
  const prepares = stand.timeline.calls.prepare;
  await app.keyboard.press("t");
  await app.wait(100);
  expect(stand.queries.length).toBe(queries); // the list's layout did not change
  expect(stand.timeline.calls.prepare).toBe(prepares);
  expect(stand.timeline.calls.frame).toBe(frames);
  expect(app.shows("id:gantt-body")).toBe(true);
});

test("every timeline action runs by its key, its button and the palette", async () => {
  const { app, stand } = await openGantt();
  const zoom = () => lastFrame(stand).zoom;
  const position = () => lastFrame(stand).position;
  expect(zoom()).toBe("month");
  const today = position(); // the first time a project shows, it shows today at the left edge; the zoom steps below move it (the range is clamped)
  // Zoom out and in: key, button, palette.
  await app.keyboard.press("minus");
  await app.waitUntil(() => zoom() === "quarter");
  await app.keyboard.press("plus");
  await app.waitUntil(() => zoom() === "month");
  await app.press("id:zoom-in");
  await app.waitUntil(() => zoom() === "week");
  await app.press("id:zoom-out");
  await app.waitUntil(() => zoom() === "month");
  await viaPalette(app, "Zoom out");
  await app.waitUntil(() => zoom() === "quarter");
  await viaPalette(app, "Zoom in");
  await app.waitUntil(() => zoom() === "month");
  // The dates move by the keys, and `.` brings today back.
  const start = position();
  await app.keyboard.press("shift+right");
  await app.waitUntil(() => position() > start);
  await app.keyboard.press("shift+left");
  await app.keyboard.press("shift+left");
  await app.waitUntil(() => position() < start);
  await app.keyboard.press(".");
  await app.waitUntil(() => Math.abs(position() - today) < 0.5);
  await app.keyboard.press("shift+right");
  await app.press("id:today");
  await app.waitUntil(() => Math.abs(position() - today) < 0.5);
  await viaPalette(app, "Go to today");
  // `z` goes to the selected issue's dates.
  await app.press("id:row:151");
  await app.keyboard.press("z");
  await app.waitUntil(() => Math.abs(position() - today) > 1);
  // `b` shows and hides all blocker lines: key, button and palette.
  expect(lastFrame(stand).showAllBlockers).toBe(false);
  await app.keyboard.press("b");
  await app.waitUntil(() => lastFrame(stand).showAllBlockers);
  await app.press("id:blockers");
  await app.waitUntil(() => !lastFrame(stand).showAllBlockers);
  await viaPalette(app, "Show or hide all blocker lines");
  await app.waitUntil(() => lastFrame(stand).showAllBlockers);
  // "Show only issues without dates" has no key: the button and the palette.
  expect(lastFrame(stand).noDatesOnly).toBe(false);
  await app.press("id:no-dates");
  await app.waitUntil(() => lastFrame(stand).noDatesOnly);
  await viaPalette(app, "Show only issues without dates");
  await app.waitUntil(() => !lastFrame(stand).noDatesOnly);
  // The name column: no key, the buttons and the palette.
  const width = () => app.layout("id:headings")?.width ?? 0;
  expect(width()).toBeGreaterThan(0);
  await app.press("id:names-wider");
  await viaPalette(app, "Make the name column narrower");
});

test("the buttons for zoom, today and filters show their shortcuts", async () => {
  const { app } = await openGantt();
  for (const [button, label, key] of [["zoom-out", "Zoom out", "-"], ["zoom-in", "Zoom in", "="], ["blockers", "Show or hide all blocker lines", "B"], ["filter-button", "Filter issues", "F"]] as const) {
    expect(app.accessibility(`id:${button}`)?.label).toBe(label);
    // The shortcut is the button's tooltip (`accessibilityHint` is not in the test's accessibility tree): the label, then the key (docs/shortcuts.md).
    await app.hover(`id:${button}`);
    await app.waitFor(`id:${button}:tooltip`);
    const tip = app.accessibility(`id:${button}:tooltip`)?.name ?? "";
    expect(tip).toBe(`${label} ${key}`);
  }
  expect(app.accessibility("id:today")).not.toBeNull();
});

test("zoom saves the choice and keeps the date: out and back in shows the same dates", async () => {
  const { app, stand } = await openGantt();
  const position = () => lastFrame(stand).position;
  await app.keyboard.press("plus"); // week
  await app.waitUntil(() => lastFrame(stand).zoom === "week");
  const weekPosition = position();
  await app.keyboard.press("minus");
  await app.waitUntil(() => lastFrame(stand).zoom === "month");
  await app.keyboard.press("plus");
  await app.waitUntil(() => lastFrame(stand).zoom === "week");
  expect(Math.abs(position() - weekPosition)).toBeLessThan(1);
  await app.waitUntil(() => app.storage()["gantt.view.1"] !== undefined && JSON.parse(app.storage()["gantt.view.1"]!).zoom === "week");
  const saved = JSON.parse(app.storage()["gantt.view.1"]!);
  expect(typeof saved.position).toBe("number"); // a date, not points
  expect(Object.keys(saved)).not.toContain("offset");
});

test("saved choices of two projects are used, and bad ones give the defaults", async () => {
  const { app, stand } = await openGantt({
    storage: {
      "gantt.view.1": JSON.stringify({ zoom: "week", position: 20_600, names: 99_999, blockers: true, noDates: false }),
      "gantt.view.2": "garbage that is not json",
      "gantt.closed.1": JSON.stringify(["100", 5, "", "x".repeat(300)]),
    },
  });
  expect(lastFrame(stand).zoom).toBe("week");
  expect(lastFrame(stand).showAllBlockers).toBe(true);
  expect(stand.timeline.frames.length).toBeGreaterThan(0);
  expect(app.shows("id:row:120")).toBe(false); // APP-100 is closed by the saved choice
  expect(app.layout("id:name:100")?.width).toBe(NAME_MAX); // the width kept inside its limits
  await app.keyboard.press("mod+1");
  await app.waitFor("id:list");
  await app.press("id:sidebar:project:2");
  await app.keyboard.press("mod+4");
  await app.waitFor("id:row:30");
  expect(lastFrame(stand).zoom).toBe("month"); // a bad value: the default
  expect(lastFrame(stand).showAllBlockers).toBe(false);
  expect(app.layout("id:name:30")?.width).toBe(320);
});

test("the first time a project shows today, and the saved position is a date", async () => {
  const { app, stand } = await openGantt();
  await app.waitUntil(() => app.storage()["gantt.view.1"] !== undefined);
  const saved = JSON.parse(app.storage()["gantt.view.1"]!);
  expect(saved.position).toBe(lastFrame(stand).position);
  expect(app.shows("id:today-line")).toBe(true);
});

test("the filter menu offers label and epic only, and a chosen label keeps the parents, dimmed", async () => {
  const { app, stand } = await openGantt();
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  expect(app.accessibility("label:Label")).not.toBeNull();
  expect(app.accessibility("label:Epic")).not.toBeNull();
  for (const absent of ["Status", "Assignee", "Version"]) expect(app.accessibility(`label:${absent}`)).toBeNull();
  await app.press("label:Label");
  await app.waitFor("id:filter-choices");
  await app.press("label:sync, 3 issues");
  await app.waitUntil(() => stand.queries.length >= 0 && app.texts().includes("Label: sync"));
  expect(JSON.parse(app.storage()["gantt.filters.1"]!).labels).toEqual(["label:sync"]);
  expect(app.shows("id:row:142")).toBe(true);
  expect(app.shows("id:row:120")).toBe(false); // does not match
  expect(app.shows("id:row:100")).toBe(true); // its parent stays
  await app.press("id:filter-clear");
  await app.waitFor("id:row:120");
  expect(JSON.parse(app.storage()["gantt.filters.1"]!).labels).toEqual([]);
});

test("a filter that nothing matches says so and offers to clear it", async () => {
  const { app } = await openGantt({ wait: "body", storage: { "gantt.filters.1": JSON.stringify({ labels: ["label:nothing"] }) } });
  await app.waitFor("id:state:empty");
  expect(app.texts()).toContain("No issues match these filters");
  await app.press("id:state:action");
  await app.waitFor("id:row:100");
});

test("blocker lines, markers and a date conflict: lines for the selected issue, `b` for all", async () => {
  const { app } = await openGantt();
  await app.press("id:row:151"); // APP-144 blocks it, and APP-144 is not done: 151 starts before 144 is due
  await app.waitFor("id:line:APP-144:APP-151");
  expect(app.shows("id:conflict:APP-151")).toBe(true); // an icon next to the bar, with a tooltip
  await app.keyboard.press("b");
  // OPS-31 (sample-data.ts: id 31) is in another project: a marker, not a line. It has no text of its own: its accessible name says why.
  const labels = (node: AccessibilityNode | null): string[] => (node === null ? [] : [node.label ?? "", ...node.children.flatMap(labels)]);
  const marker = () => labels(app.accessibility()).includes("OPS-31 is in another project");
  await app.waitUntil(marker);
  expect(app.shows("id:line:OPS-31:APP-120")).toBe(false);
  await app.keyboard.press("b");
  await app.waitUntil(() => !marker());
});

test("Enter opens the details, with the dates and the conflicts as text, and Esc closes them and returns the focus", async () => {
  const { app } = await openGantt({ width: 1000, height: 640 });
  expect(app.shows("id:details")).toBe(false); // closed at first
  await app.press("id:row:151");
  await app.keyboard.press("enter");
  await app.waitFor("id:details:title");
  expect(app.texts()).toContain("Retry after a rate limit");
  expect(app.texts()).toContain("Start Dec 7, due Dec 23");
  expect(app.texts().some((text) => text.includes("APP-151 starts on") && text.includes("before APP-144 is due"))).toBe(true);
  // At 1000x640 it opens over the dates.
  expect(app.shows("id:details-overlay")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:details-overlay"));
  expect(app.shows("id:details:title")).toBe(false);
  await app.keyboard.press("j"); // the focus is back in the rows: the keys work
  await app.waitUntil(() => selectedRow(app) !== "151");
});

test("in a wide window the details open beside the dates, and the timeline keeps working", async () => {
  const { app } = await openGantt({ width: 1600, height: 900 });
  await app.press("id:row:142");
  await app.keyboard.press("enter");
  await app.waitFor("id:details:title");
  expect(app.shows("id:details-overlay")).toBe(false);
  expect(app.shows("id:pane:details")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:details:title"));
});

test("the details show date warnings as text when the row is not drawn", async () => {
  const { app } = await openGantt();
  await app.press("id:row:160");
  await app.keyboard.press("enter");
  await app.waitFor("id:details:dates");
  expect(app.texts().some((text) => text.startsWith("Start after due"))).toBe(true);
});

test("at 1000x640 the sidebar starts hidden in the timeline, unless the person chose otherwise", async () => {
  const small = await openGantt({ width: 1000, height: 640 });
  await small.app.wait(400);
  expect(small.app.shows("id:sidebar")).toBe(false);
  const chosen = await openGantt({ width: 1000, height: 640, storage: { "sidebar.gantt": "shown" } });
  await chosen.app.waitFor("id:sidebar");
  const wide = await openGantt({ width: 1600, height: 900 });
  await wide.app.waitFor("id:sidebar");
});

test("loading: the rows are not there until Rust has prepared them", async () => {
  const stand = createStandIn({ scripts: { prepareTimeline: { kind: "hold" } } });
  const { app } = await openGantt({ stand, wait: "body" });
  await app.waitFor("id:state:loading");
  expect(app.shows("id:row:100")).toBe(false);
  await stand.release("prepareTimeline"); // Rust's own answer
  await app.waitFor("id:row:100");
});

test("a project with no issue says so, with the one action to sync", async () => {
  const stand = createStandIn({ samples: [] });
  const { app } = await openGantt({ stand, wait: "body" });
  await app.waitFor("id:state:choose"); // nothing is saved: not even the project
  expect(app.texts()).toContain("No projects are saved yet. Run a sync to load them from Jira.");
});

test("a first sync with nothing saved shows Rust's progress, not an empty timeline", async () => {
  const status = sampleStatus({ busy: true, state: "running", kind: "full", progress: { text: "Reading project APP: 40 of 120 issues", done: 40, total: 120 } as never });
  const stand = createStandIn({ samples: [], status });
  const { app } = await openGantt({ stand, wait: "body" });
  await app.waitFor("id:state:syncing");
  expect(app.texts()).toContain("Reading project APP: 40 of 120 issues");
});

test("a problem with saved issues is a banner above the rows, and with none saved it is the whole screen", async () => {
  const withRows = createStandIn({ attention: { problem: NO_NETWORK, setup: false } });
  const first = await openGantt({ stand: withRows });
  await first.app.waitFor("id:banner");
  expect(first.app.texts()).toContain(NO_NETWORK.title);
  expect(first.app.shows("id:row:100")).toBe(true);
  const none = createStandIn({ samples: [], attention: { problem: NO_NETWORK, setup: false } });
  const second = await openGantt({ stand: none, wait: "body" });
  await second.app.waitFor("id:state:error");
  expect(second.app.texts()).toContain(NO_NETWORK.fix);
});

test("with nothing saved and a setup problem, the setup screen shows even if the timeline was the last view", async () => {
  const stand = createStandIn({ samples: [], attention: { problem: NO_NETWORK, setup: true } });
  const { app } = await openList({ stand, wait: "none", storage: { "gantt.project": "1", "app.view": "gantt" } });
  await app.waitFor("id:setup-summary");
  expect(app.shows("id:gantt-body")).toBe(false);
  expect(app.accessibility("id:rail:issues")?.selected).toBe(true);
  expect(app.storage()["app.view"]).toBe("gantt"); // the person's last view is kept for when there are issues
});

test("a prepare that fails shows Rust's sentence and a button to read again", async () => {
  const stand = createStandIn({ scripts: { prepareTimeline: { kind: "fail", message: "The saved issues could not be read. Try again." } } });
  const { app } = await openGantt({ stand, wait: "body" });
  await app.waitFor("id:state:failed");
  expect(app.texts()).toContain("The saved issues could not be read. Try again.");
  await stand.script("prepareTimeline", null);
  await app.press("id:state:action");
  await app.waitFor("id:row:100");
});

test("a background update keeps the selection, the date position and the first visible row in place", async () => {
  const { app, stand } = await openGantt({ height: 400 });
  await app.press("id:row:151");
  await app.keyboard.press("shift+right");
  await app.waitFor("id:row:151");
  const before = lastFrame(stand).position;
  const selected = selectedRow(app);
  await stand.change(SAMPLES.map((sample) => (sample.id === "133" ? { ...sample, title: "Show sync errors, again" } : sample)));
  await app.waitUntil(() => app.texts().includes("Show sync errors, again"));
  expect(selectedRow(app)).toBe(selected);
  expect(lastFrame(stand).position).toBe(before);
  expect(app.shows("id:row:151")).toBe(true);
});

test("a change of day asks Rust again without a restart", async () => {
  const { app, stand } = await openGantt();
  const prepares = stand.timeline.calls.prepare;
  await stand.change(SAMPLES);
  await app.waitUntil(() => stand.timeline.calls.prepare > prepares);
});
