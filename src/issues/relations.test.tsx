// The relationships in the details pane (story 4.2), through the real App.tsx with a stand-in session
// (`openRealApp` through `openList`): the sections, `r`, j and k, the arrows, Enter, Esc and the mouse, the
// focus at each step, the list selection that never moves while the cursor does, opening an issue that is in the
// rows, under closed rows, under a filter and outside the view, Cmd+R, o and Cmd+Shift+C in both panes, back and
// forward with the place restored, late answers, issues that disappear, issues that are not saved, accessible
// names, both themes and sizes, and the palette. Rust makes every relationship and every sentence
// (ext/jira/src/relations.rs, with Rust tests): the stand-in gives made-up ones (`sample-relations.ts`).
// NONE OF THESE TESTS HAS BEEN RUN. The names of rendered texts and the way a headless window reports focus
// and the accessibility `selected` and `disabled` flags are guesses until they are.

import { expect, test } from "nsh/test";

import { DWELL_MS } from "./relations-state";
import { SAMPLES } from "./sample-data";
import { sampleDetails } from "./sample-details";
import { sampleRelations } from "./sample-relations";
import { createStandInClient as createStandIn, type StandInClient } from "./bridge-client";
import { openList as openListDriver, selected, type ListApp, type ListOptions } from "./test-driver";

const openList = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openListDriver({ ...options, stand: options.stand ?? createStandIn() });

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const ORDER = ["100", "120", "142", "143", "144", "151", "110"];
const inAll = (extra: Parameters<typeof openList>[0] = {}) => openList({ storage: STORAGE, ...extra });
const entry = (id: string) => `id:rel:${id}`;
const cursor = (app: ListApp, id: string) => app.accessibility(entry(id))?.selected === true;
const paneTitle = (app: ListApp) => app.accessibility("id:details:title")?.name;
const last = <T,>(list: readonly T[]) => list[list.length - 1]!;

test("the sections show in the documented order, empty ones are left out, and each entry has Rust's accessible name", async () => {
  const { app } = await inAll({ stand: createStandIn({ details: { "142": sampleDetails("142") } }) });
  await app.press("id:row:142");
  await app.waitFor(entry("parents:100"));
  const y = (id: string) => app.layout(id)!.y;
  expect(y("id:rel:section:parents")).toBeLessThan(y("id:rel:section:children"));
  expect(y(entry("children:143"))).toBeLessThan(y("id:details:description"));
  expect(y("id:details:props")).toBeLessThan(y("id:rel:section:parents")); // after the properties, before the description
  expect(app.shows("id:rel:section:blocked-by")).toBe(false); // 142 has no blockers
  expect(app.shows("id:rel:section:links")).toBe(false);
  expect(app.accessibility(entry("children:143"))?.name).toContain("APP-143, Save the selected ID. Status: Done.");
  expect(app.texts()).toContain("APP-100");
  expect(app.texts()).toContain("1/2"); // the done count of the children, Rust's text
});

test("blockers, other links and an issue that is not saved are shown with Rust's words, never as open or done", async () => {
  const { app } = await inAll();
  await app.press("id:row:151");
  await app.waitFor(entry("blocked-by:144"));
  expect(app.accessibility("id:rel:blocked-by:144:state")?.name).toBe("Open");
  expect(app.shows("id:rel:group:links:is duplicated by")).toBe(true);
  expect(app.shows(entry("link:151>800"))).toBe(true);
  expect(app.accessibility(entry("link:151>800"))?.name).toContain("Not saved here. Only its ID is known.");
  await app.press("id:row:115"); // blocked by an issue that is not saved
  await app.waitFor(entry("blocked-by:999"));
  expect(app.accessibility("id:rel:blocked-by:999:state")?.name).toBe("Not known whether it is done");
  expect(app.accessibility(entry("blocked-by:999"))?.name).not.toMatch(/Open\.|Done\./);
});

test("they show as soon as the selection does, also when the details were never fetched", async () => {
  const stand = createStandIn();
  const { app } = await inAll({ stand });
  await stand.script("readRelations", { kind: "hold" });
  await app.waitFor(entry("children:120"));
  expect(stand.reads).toEqual(["100"]); // the details were asked for, and have none saved
  expect(app.shows("id:details:missing") || app.shows("id:details:progress")).toBe(true);
  expect(app.shows("id:details:props")).toBe(false);
});

test("r moves the focus to the relationships, and the first entry gets the cursor", async () => {
  const { app } = await inAll();
  await app.waitFor(entry("children:120"));
  expect(cursor(app, "children:120")).toBe(false); // no cursor before the focus is here
  await app.keyboard.press("r");
  await app.waitUntil(() => cursor(app, "children:120"));
  await app.waitFor("id:hint:relations.next"); // the hint bar follows the focus
  expect(app.shows("id:hint:relations.open")).toBe(true);
  expect(selected(app, ORDER)).toBe("100");
});

test("r also works from the details pane, and does nothing for an issue with no relationships", async () => {
  // APP-110 is a leaf only in this fixture; the base samples give it APP-112 and APP-115.
  const { app } = await inAll({ stand: createStandIn({ samples: SAMPLES.filter((sample) => !["112", "115"].includes(sample.id)) }) });
  await app.keyboard.press("enter"); // the focus is in the details
  await app.waitFor("id:hint:details.back");
  await app.keyboard.press("r");
  await app.waitUntil(() => cursor(app, "children:120"));
  await app.keyboard.press("escape");
  await app.keyboard.press("escape"); // back to the list
  await app.press("id:row:110"); // no parent, no children, no links
  await app.waitUntil(() => paneTitle(app) === "New navigation");
  expect(app.shows("id:hint:relations.focus")).toBe(false); // disabled: not offered
  await app.keyboard.press("r");
  expect(app.shows("id:hint:relations.next")).toBe(false);
});

test("j, k and the arrows move the cursor between entries, and never change or scroll the list", async () => {
  const { app } = await inAll();
  await app.waitFor(entry("children:120"));
  const before = app.layout("id:row:100")!.y;
  await app.keyboard.press("r");
  await app.keyboard.press("j");
  await app.waitUntil(() => cursor(app, "children:142"));
  await app.keyboard.press("down");
  await app.waitUntil(() => cursor(app, "children:151"));
  await app.keyboard.press("down"); // the last entry: it stays
  expect(cursor(app, "children:151")).toBe(true);
  await app.keyboard.press("k");
  await app.waitUntil(() => cursor(app, "children:142"));
  await app.keyboard.press("up");
  await app.waitUntil(() => cursor(app, "children:120"));
  expect(selected(app, ORDER)).toBe("100");
  expect(app.layout("id:row:100")!.y).toBe(before);
});

test("the arrow keys scroll the pane as before while the relationships do not have the focus", async () => {
  const { app } = await inAll();
  await app.keyboard.press("enter"); // the focus is in the details, not in the relationships
  await app.waitFor("id:hint:details.back");
  await app.keyboard.press("j");
  await app.keyboard.press("down");
  expect(app.shows("id:hint:relations.next")).toBe(false);
  expect(selected(app, ORDER)).toBe("100");
});

test("Enter opens the entry: the list selects it, the pane shows it, and the focus stays in the relationships", async () => {
  const { app } = await inAll();
  await app.waitFor(entry("children:142"));
  await app.keyboard.press("r");
  await app.keyboard.press("j"); // 142
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
  expect(selected(app, ORDER)).toBe("142");
  await app.waitFor(entry("parents:100"));
  await app.waitUntil(() => cursor(app, "parents:100")); // the cursor is on the first entry of the new issue
  await app.waitFor("id:hint:relations.open");
});

test("a press on an entry opens it, with the mouse alone", async () => {
  const { app } = await inAll();
  await app.waitFor(entry("children:142"));
  await app.press(entry("children:142"));
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
  expect(selected(app, ORDER)).toBe("142");
});

test("Esc goes one step at a time: the relationships, the rest of the pane, the list", async () => {
  const { app } = await inAll();
  await app.keyboard.press("r");
  await app.waitFor("id:hint:relations.leave");
  await app.keyboard.press("escape");
  await app.waitFor("id:hint:details.back"); // the pane's own hint: the focus is still in the pane
  expect(cursor(app, "children:120")).toBe(false);
  expect(app.shows("id:hint:relations.next")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.shows("id:hint:list.next") || app.shows("id:hint:list.layout"));
  expect(selected(app, ORDER)).toBe("100");
});

test("opening an issue under a closed parent opens the parent as a person would, and saves it", async () => {
  const { app, stand } = await inAll({ storage: { ...STORAGE, "issues.closed.all": JSON.stringify(["142"]) } });
  await app.press("id:row:142");
  await app.waitFor(entry("children:143"));
  expect(app.shows("id:row:143")).toBe(false); // hidden by the closed row
  await app.keyboard.press("r");
  await app.keyboard.press("j"); // children:143 (parents:100 is first)
  await app.keyboard.press("enter");
  await app.waitFor("id:row:143");
  await app.waitUntil(() => selected(app, ORDER) === "143");
  expect(last(stand.queries).closed).toEqual([]); // the saved closed rows changed, as if the person opened them
  expect(JSON.parse(app.storage()["issues.closed.all"] ?? "[]")).toEqual([]);
  expect(paneTitle(app)).toBe("Save the selected ID");
});

test("under a filter the filter's temporary closed rows change, never the saved ones and never the filter", async () => {
  const V7 = { "issues.filters.all": JSON.stringify({ versions: ["version:7"] }), "issues.closed.all": JSON.stringify(["110"]) };
  const { app, stand } = await inAll({ storage: { ...STORAGE, ...V7 } });
  await app.press("id:row:142");
  await app.keyboard.press("space"); // closed during the filter: temporary
  await app.waitUntil(() => !app.shows("id:row:143"));
  expect(last(stand.queries).filterClosed).toEqual(["142"]);
  await app.keyboard.press("r");
  await app.keyboard.press("j"); // children:143
  await app.keyboard.press("enter");
  await app.waitFor("id:row:143");
  expect(last(stand.queries).filterClosed).toEqual([]);
  expect(last(stand.queries).closed).toEqual(["110"]); // the saved closed rows are as they were
  expect(last(stand.queries).filters.versions).toEqual(["version:7"]); // and so is the filter
  expect(JSON.parse(app.storage()["issues.closed.all"]!)).toEqual(["110"]);
});

test("an issue that the view cannot show is shown in the pane only: no change of view, filters, closed rows or selection", async () => {
  const V7 = { "issues.filters.all": JSON.stringify({ versions: ["version:7"] }) };
  const { app, stand } = await inAll({ storage: { ...STORAGE, ...V7 } });
  await app.press("id:row:142");
  await app.waitFor(entry("children:144")); // 144 has no version 7: the filter hides it
  const queries = stand.queries.length;
  await app.keyboard.press("r");
  await app.keyboard.press("j");
  await app.keyboard.press("j"); // children:144
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Test with reordered rows");
  expect(selected(app, ORDER)).toBe("142"); // the list's selection did not move
  expect(app.shows("id:row:144")).toBe(false);
  expect(app.texts()).toContain("This issue is not in the list you are looking at. Change the view or the filters to see it there.");
  expect(last(stand.queries).filters.versions).toEqual(["version:7"]);
  expect(stand.queries.length).toBeLessThanOrEqual(queries + 1); // at most the trial read: nothing was saved
  expect(JSON.parse(app.storage()["issues.filters.all"]!)).toEqual({ versions: ["version:7"] });
});

test("selecting a row in the list shows that row again, also when it is the selected row", async () => {
  const V7 = { "issues.filters.all": JSON.stringify({ versions: ["version:7"] }) };
  const { app } = await inAll({ storage: { ...STORAGE, ...V7 } });
  await app.press("id:row:142");
  await app.keyboard.press("r");
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("enter"); // 144: not in the rows
  await app.waitUntil(() => paneTitle(app) === "Test with reordered rows");
  await app.press("id:row:142"); // the selected row again
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
  await app.press("id:row:143");
  await app.waitUntil(() => paneTitle(app) === "Save the selected ID");
});

test("Cmd+R, o and Cmd+Shift+C act on the shown issue when the details have the focus, and on the selected row when the list does", async () => {
  const V7 = { "issues.filters.all": JSON.stringify({ versions: ["version:7"] }) };
  const { app, stand, opened, copied } = await inAll({ storage: { ...STORAGE, ...V7 } });
  await app.press("id:row:142");
  await app.keyboard.press("r");
  await app.keyboard.press("j");
  await app.keyboard.press("j");
  await app.keyboard.press("enter"); // the pane shows 144, the list selects 142
  await app.waitUntil(() => paneTitle(app) === "Test with reordered rows");
  await app.keyboard.press("o");
  await app.waitUntil(() => opened.length === 1);
  expect(opened).toEqual(["https://example.test/browse/APP-144"]);
  await app.keyboard.press("mod+shift+c");
  await app.waitUntil(() => copied.length === 1);
  expect(copied).toEqual(["APP-144"]);
  await app.keyboard.press("mod+r");
  await app.waitUntil(() => stand.refreshes.some((r) => r.explicit));
  expect(last(stand.refreshes.filter((r) => r.explicit)).issueId).toBe("144");
  // Back in the list: the same keys act on the selected row.
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("o");
  await app.waitUntil(() => opened.length === 2);
  expect(opened[1]).toBe("https://example.test/browse/APP-142");
  await app.keyboard.press("mod+shift+c");
  await app.waitUntil(() => copied.length === 2);
  expect(copied[1]).toBe("APP-142");
  await app.keyboard.press("mod+r");
  await app.waitUntil(() => stand.refreshes.some((r) => r.explicit && r.issueId === "142"));
});

test("back and forward return to the issue and to the entry that had the cursor", async () => {
  const { app } = await inAll();
  await app.waitFor(entry("children:142"));
  await app.keyboard.press("r");
  await app.keyboard.press("j"); // 142
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
  await app.waitFor(entry("children:144"));
  await app.keyboard.press("j"); // parents:100 is first: now children:143
  await app.keyboard.press("j"); // children:144
  await app.waitUntil(() => cursor(app, "children:144"));
  await app.keyboard.press("enter"); // 144
  await app.waitUntil(() => paneTitle(app) === "Test with reordered rows");
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
  await app.waitUntil(() => cursor(app, "children:144")); // the place in the relationships
  expect(selected(app, ORDER)).toBe("142");
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => paneTitle(app) === "Faster sync");
  await app.keyboard.press("mod+]");
  await app.keyboard.press("mod+]");
  await app.waitUntil(() => paneTitle(app) === "Test with reordered rows");
  expect(app.accessibility("id:details:forward")?.disabled).toBe(true); // nothing after the last step
});

test("the buttons in the pane go back and forward, and are disabled when there is no step", async () => {
  const { app } = await inAll();
  await app.waitFor("id:details:back");
  expect(app.accessibility("id:details:back")?.disabled).toBe(true);
  expect(app.accessibility("id:details:forward")?.disabled).toBe(true);
  await app.keyboard.press("r");
  await app.keyboard.press("j");
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
  expect(app.accessibility("id:details:back")?.disabled).toBe(false);
  await app.press("id:details:back");
  await app.waitUntil(() => paneTitle(app) === "Faster sync");
  expect(app.accessibility("id:details:forward")?.disabled).toBe(false);
  await app.press("id:details:forward");
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
});

test("opening something after going back drops the forward history", async () => {
  const { app } = await inAll();
  await app.waitFor(entry("children:142"));
  await app.keyboard.press("r");
  await app.keyboard.press("j");
  await app.keyboard.press("enter"); // 142
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => paneTitle(app) === "Faster sync");
  await app.waitFor(entry("children:151"));
  await app.press(entry("children:151")); // a new step
  await app.waitUntil(() => paneTitle(app) === "Retry after a rate limit");
  expect(app.accessibility("id:details:forward")?.disabled).toBe(true);
});

test("a quick j and k do not fill the history, but an issue that stays selected does", async () => {
  const { app } = await inAll();
  await app.wait(DWELL_MS + 200); // APP-100 stayed: it is a step
  for (const key of ["j", "j", "j", "k", "j", "j"]) await app.keyboard.press(key);
  expect(app.accessibility("id:details:back")?.disabled).toBe(true); // nothing passed became a step
  await app.wait(DWELL_MS + 300); // the last one stayed
  expect(app.accessibility("id:details:back")?.disabled).toBe(false);
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => paneTitle(app) === "Faster sync");
  expect(selected(app, ORDER)).toBe("100");
});

test("Enter in the list is an issue opened on purpose: a step at once", async () => {
  const { app } = await inAll();
  await app.wait(DWELL_MS + 200);
  await app.keyboard.press("j");
  await app.keyboard.press("enter"); // no wait
  await app.waitUntil(() => app.accessibility("id:details:back")?.disabled === false);
});

test("back to an issue that disappeared shows what is known and never jumps to another issue", async () => {
  const { app, stand } = await inAll();
  await app.waitFor(entry("children:142"));
  await app.keyboard.press("r");
  await app.keyboard.press("j");
  await app.keyboard.press("enter"); // 142
  await app.waitUntil(() => paneTitle(app) === "Keep the selected issue");
  await app.keyboard.press("j"); // children:143
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Save the selected ID");
  await stand.change(SAMPLES.filter((sample) => sample.id !== "142")); // 142 is gone
  await app.keyboard.press("mod+[");
  await app.waitUntil(() => paneTitle(app) === "Title not known");
  expect(app.texts()).toContain("an issue that is not saved");
  // The list always has its own row "Faster sync" (APP-100 is the parent, and it is not gone): the pane must add no second one.
  expect(app.texts().filter((text) => text === "Faster sync")).toHaveLength(1); // no other issue took its place in the pane
  expect(app.accessibility("id:details:open")?.disabled).toBe(true); // no key: no Open in Jira
});

test("a late answer for another issue never replaces the shown one, and an older revision is dropped", async () => {
  const stand = createStandIn();
  const { app } = await inAll({ stand });
  await stand.script("readRelations", { kind: "hold" });
  const reads = stand.relationReads.length;
  await app.waitFor(entry("children:142"));
  await app.press("id:row:142"); // an answer that is held
  await app.waitUntil(() => stand.relationReads.length === reads + 1);
  await app.press("id:row:143"); // a newer one
  await app.waitUntil(() => stand.relationReads.length === reads + 2);
  await stand.release("readRelations", sampleRelations("143", SAMPLES, 5), 1);
  await app.waitFor(entry("parents:142"));
  await stand.release("readRelations", sampleRelations("142", SAMPLES, 5)); // late
  await app.wait(150);
  expect(app.shows(entry("children:143"))).toBe(false); // 142's children are not on screen
  expect(app.shows(entry("parents:142"))).toBe(true);
});

test("a new revision reads the relationships again, and keeps what shows until the answer comes", async () => {
  const { app, stand } = await inAll();
  await app.waitFor(entry("children:142"));
  const before = stand.relationReads.length;
  await stand.change(SAMPLES.map((sample) => (sample.id === "144" ? { ...sample, category: "done" as const, status: "Done" } : sample)));
  await app.waitUntil(() => stand.relationReads.length > before);
  expect(app.shows(entry("children:142"))).toBe(true);
});

test("the palette opens the parent, the first open blocker and the first child, and shows an action with nothing to open as disabled", async () => {
  const { app } = await inAll();
  await app.press("id:row:142");
  await app.waitFor(entry("parents:100"));
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "the parent");
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Faster sync");
  // The first open blocker of 151 is 144; 100 has no blocker, so that action is disabled there.
  await app.press("id:row:151");
  await app.waitFor(entry("blocked-by:144"));
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "first open blocker");
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Test with reordered rows");
  // 100 has no parent: the action is shown, and disabled.
  await app.press("id:row:100");
  await app.waitFor(entry("children:120"));
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "the parent");
  await app.waitUntil(() => app.accessibility("label:Open the parent")?.disabled === true);
  await app.keyboard.press("escape"); // clear the search first
  await app.keyboard.press("escape"); // then close the palette
  await app.waitUntil(() => !app.shows("id:palette-command"));
  // 110 has children: the first one is APP-112.
  await app.press("id:row:110");
  await app.waitFor(entry("children:112"));
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", "first child");
  await app.keyboard.press("enter");
  await app.waitUntil(() => paneTitle(app) === "Switch views from the rail");
});

test("an entry for an issue that is not saved opens in the pane with what the link says", async () => {
  const { app } = await inAll();
  await app.press("id:row:151");
  await app.waitFor(entry("link:151>800"));
  await app.press(entry("link:151>800"));
  await app.waitUntil(() => paneTitle(app) === "Title not known");
  expect(app.texts()).toContain("Not saved here. Only its ID is known.");
  expect(selected(app, ORDER)).toBe("151"); // the list did not change
  expect(app.accessibility("id:details:open")?.disabled).toBe(true);
});

test("the relationships fit the pane at 1000x640 in both themes", async () => {
  for (const colorScheme of ["light", "dark"] as const) {
    const { app } = await inAll({ width: 1000, height: 640, colorScheme });
    await app.press("id:row:142");
    await app.waitFor(entry("children:143"));
    const pane = app.layout("id:pane:details")!;
    const row = app.layout(entry("children:143"))!;
    expect(row.x).toBeGreaterThanOrEqual(pane.x);
    expect(row.x + row.width).toBeLessThanOrEqual(pane.x + pane.width);
    expect(app.accessibility(entry("children:143"))?.name).toContain("Status:"); // the status is words too, not colour alone
    app.dispose();
  }
});
