// The details pane, through the real App.tsx with a stand-in session (`openRealApp` through `openList`):
// the order saved-then-fresh, late answers that must never replace a newer selection, every state,
// Enter, Esc, Cmd+R, the scroll position, the one rich text component, links, both themes and the
// small window. Rust makes the details and every sentence (ext/jira/src/detail*.rs, with Rust tests): the stand-in
// gives made-up ones, so these tests check that TSX draws them, orders its calls and keeps its own state
// straight. NONE OF THESE TESTS HAS BEEN RUN, and the names of rendered texts and the way a headless
// window presses a link inside a TextView are guesses until they are.

import { expect, test } from "nsh/test";
import type { DetailsRefresh, DetailsView } from "jira";

import { RICH_TEXT_OPTIONS } from "../ui/rich-text";
import { SAMPLES, sampleStatus } from "./sample-data";
import { manyComments, note, sampleDetails, text } from "./sample-details";
import { createStandInClient as createStandIn, type StandInClient } from "./bridge-client";
import { openList as openListDriver, selected, type ListOptions } from "./test-driver";

const openList = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openListDriver({ ...options, stand: options.stand ?? createStandIn() });

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const ORDER = ["100", "120", "142", "143", "144", "151", "110"]; // the first rows of All Issues in the tree

const desc = (id: string, markdown: string, extra: Partial<DetailsView> = {}) => sampleDetails(id, { description: text(markdown), ...extra });
const updated = (details: DetailsView): DetailsRefresh => ({ issueId: details.issueId, outcome: "updated", text: null, details });
const said = (issueId: string, outcome: DetailsRefresh["outcome"], sentence: string): DetailsRefresh => ({ issueId, outcome, text: sentence, details: null });
const texts = (app: { texts(): string[] }) => app.texts().join("\n");

test("the row summary shows at once, then the saved details, then the fresh ones", async () => {
  const stand = createStandIn({ details: { "100": desc("100", "Saved text.") }, scripts: { refreshDetails: { kind: "hold" } } });
  const { app } = await openList({ stand, storage: STORAGE });
  expect(app.shows("id:details:title")).toBe(true); // the row, at once
  await app.waitUntil(() => app.texts().includes("Saved text."));
  expect(app.shows("id:details:progress")).toBe(true); // refreshing: a small line, the old details stay
  expect(app.texts()).toContain("Updated at 09:30");
  await stand.release("refreshDetails", updated(desc("100", "Fresh text.", { updatedText: "Updated at 09:31" })));
  await app.waitUntil(() => app.texts().includes("Fresh text."));
  expect(app.texts()).not.toContain("Saved text.");
  expect(app.texts()).toContain("Updated at 09:31");
  expect(app.shows("id:details:progress")).toBe(false);
});

test("Rust is asked for the saved details first, then to refresh, once for each selection (not explicit)", async () => {
  const stand = createStandIn({ details: { "100": desc("100", "Saved text.") } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => stand.refreshes.length === 1);
  expect(stand.reads).toEqual(["100"]);
  expect(stand.refreshes).toEqual([{ issueId: "100", explicit: false }]);
  await app.keyboard.press("j");
  await app.waitUntil(() => stand.refreshes.length === 2);
  expect(stand.reads).toEqual(["100", "120"]);
  expect(stand.refreshes[1]).toEqual({ issueId: "120", explicit: false });
});

test("a late refresh for another issue never replaces a newer selection", async () => {
  const stand = createStandIn({ scripts: { refreshDetails: { kind: "hold" } } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => stand.refreshes.length === 1);
  await app.keyboard.press("j"); // 120 is selected now
  await app.waitUntil(() => stand.refreshes.length === 2);
  await stand.release("refreshDetails", updated(desc("120", "Description of 120.")), 1);
  await app.waitUntil(() => app.texts().includes("Description of 120."));
  await stand.release("refreshDetails", updated(desc("100", "Description of 100."))); // late
  await app.wait(150);
  expect(app.texts()).toContain("Description of 120.");
  expect(app.texts()).not.toContain("Description of 100.");
  expect(selected(app, ORDER)).toBe("120");
});

test("a late read of the saved details for another issue is dropped too", async () => {
  const stand = createStandIn({ scripts: { readDetails: { kind: "hold" } } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => stand.reads.length === 1);
  await stand.script("readDetails", { kind: "answer", value: { issueId: "120", details: desc("120", "Saved 120."), text: null } });
  await app.keyboard.press("j");
  await app.waitUntil(() => app.texts().includes("Saved 120."));
  await stand.release("readDetails", { issueId: "100", details: desc("100", "Saved 100."), text: null });
  await app.wait(150);
  expect(app.texts()).toContain("Saved 120.");
  expect(app.texts()).not.toContain("Saved 100.");
});

test("an older refresh of the same issue never replaces a newer one", async () => {
  const stand = createStandIn({ scripts: { refreshDetails: { kind: "hold" } } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => stand.refreshes.length === 1);
  await app.keyboard.press("mod+r"); // an explicit refresh of the same issue
  await app.waitUntil(() => stand.refreshes.length === 2);
  expect(stand.refreshes[1]).toEqual({ issueId: "100", explicit: true });
  await stand.release("refreshDetails", updated(desc("100", "Newer text.")), 1);
  await app.waitUntil(() => app.texts().includes("Newer text."));
  await stand.release("refreshDetails", updated(desc("100", "Older text.")));
  await app.wait(150);
  expect(app.texts()).toContain("Newer text.");
  expect(app.texts()).not.toContain("Older text.");
});

test("a refresh that ends badly shows Rust's sentence ABOVE the saved details and never hides them", async () => {
  for (const outcome of ["offline", "notAvailable", "failed", "waiting", "paused"] as const) {
    const sentence = `Rust says ${outcome}.`;
    const stand = createStandIn({ details: { "100": desc("100", "Saved text.") }, scripts: { refreshDetails: { kind: "answer", value: said("100", outcome, sentence) } } });
    const { app } = await openList({ stand, storage: STORAGE });
    await app.waitFor("id:details:notice");
    expect(app.texts()).toContain(sentence);
    expect(app.texts()).toContain("Saved text.");
    expect(app.layout("id:details:notice")!.y).toBeLessThan(app.layout("id:details:description")!.y);
    expect(app.shows("id:details:progress")).toBe(false);
    app.dispose();
  }
});

test("a refresh that ends with nothing to say shows no notice", async () => {
  for (const outcome of ["fresh", "superseded", "stopped"] as const) {
    const stand = createStandIn({ details: { "100": desc("100", "Saved text.") }, scripts: { refreshDetails: { kind: "answer", value: { issueId: "100", outcome, text: null, details: null } } } });
    const { app } = await openList({ stand, storage: STORAGE });
    await app.waitUntil(() => stand.refreshes.length === 1);
    await app.wait(100);
    expect(app.shows("id:details:notice")).toBe(false);
    expect(app.shows("id:details:progress")).toBe(false);
    expect(app.texts()).toContain("Saved text.");
    app.dispose();
  }
});

test("loading with nothing saved, then failed with nothing saved: the row stays and Rust says what is missing", async () => {
  const stand = createStandIn({ scripts: { refreshDetails: { kind: "hold" } } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitFor("id:details:progress");
  expect(app.texts()).toContain("Loading the details…");
  expect(app.shows("id:details:facts")).toBe(true); // what the row says, until the details arrive
  await stand.release("refreshDetails", said("100", "failed", "Jira answered with the error 500. Nothing was saved. The details are not saved yet."));
  await app.waitFor("id:details:notice");
  expect(app.shows("id:details:missing")).toBe(true);
  expect(app.texts()).toContain("The details of this issue are not saved yet.");
  expect(app.shows("id:details:title")).toBe(true);
  expect(app.shows("id:details:progress")).toBe(false);
});

test("no description, no comments, content that cannot be shown and a document that is too large each say so", async () => {
  const cases: [Partial<DetailsView>, string[]][] = [
    [{ description: note("empty", "No description."), comments: [], commentsTitle: "No comments" }, ["No description.", "No comments"]],
    [{ description: { state: "text", markdown: "Some text.", note: "Some content cannot be shown in proji. Open the issue in Jira to see all of it." } }, ["Some text.", "Some content cannot be shown in proji. Open the issue in Jira to see all of it."]],
    [{ description: note("large", "The description is too large to show here. Open the issue in Jira to read it.") }, ["The description is too large to show here. Open the issue in Jira to read it."]],
    [{ description: note("unknown", "The description is not known.") }, ["The description is not known."]],
  ];
  for (const [extra, expected] of cases) {
    const stand = createStandIn({ details: { "100": sampleDetails("100", extra) } });
    const { app } = await openList({ stand, storage: STORAGE });
    await app.waitFor("id:details:description");
    for (const sentence of expected) expect(app.texts()).toContain(sentence);
    app.dispose();
  }
});

test("a property that Jira did not send says Unknown, and a known one shows its value", async () => {
  const stand = createStandIn({ details: { "100": sampleDetails("100") } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitFor("id:details:prop:versions");
  expect(app.texts()).toContain("Unknown");
  expect(app.texts()).toContain("High");
  expect(app.texts()).toContain("Ada Example");
});

test("people, the status and the priority have a mark beside the words, and each comment shows its author's initials", async () => {
  const stand = createStandIn({ details: { "100": sampleDetails("100") } });
  const { app } = await openList({ stand, storage: STORAGE, height: 1600 });
  await app.waitFor("id:details:prop:assignee");
  for (const id of ["status", "priority", "assignee", "reporter"]) expect(app.shows(`id:details:mark:${id}`)).toBe(true);
  expect(app.shows("id:details:mark:labels")).toBe(false);
  expect(app.texts().filter((text) => text === "AE").length).toBe(2); // the assignee and one comment
  expect(app.texts()).toContain("In Progress");
});

test("four of the pane's buttons are icons, the change buttons also have a short word, and all keep their full names", async () => {
  const { app } = await openList({ storage: STORAGE, width: 1000, height: 640 });
  await app.waitFor("id:details:open");
  for (const [id, name] of [["back", "Go back"], ["forward", "Go forward"], ["open", "Open in Jira"], ["copy", "Copy issue key"]] as const) {
    expect(app.accessibility(`id:details:${id}`)?.name).toBe(name);
    expect(app.layout(`id:details:${id}`)!.width).toBe(28);
  }
  const pane = app.layout("id:details")!;
  for (const [id, name, word] of [["status", "Change the status", "Status"], ["assignee", "Change the assignee", "Assignee"], ["labels", "Change the labels", "Labels"], ["comment", "Write a comment", "Comment"]] as const) {
    expect(app.accessibility(`id:details:${id}`)?.name).toBe(name);
    expect(app.texts()).toContain(word);
    const button = app.layout(`id:details:${id}`)!;
    expect(button.width).toBeGreaterThan(50); // room for the word
    expect(button.x + button.width).toBeLessThanOrEqual(pane.x + pane.width);
  }
  const top = (id: string) => app.layout(`id:details:${id}`)!.y;
  expect([top("assignee"), top("comment")]).toEqual([top("status"), top("labels")]); // two rows of two
  expect(top("labels")).toBeGreaterThan(top("status"));
  expect(app.texts()).not.toContain("Change the status"); // only in the tooltip
  await app.hover("id:details:status");
  await app.waitFor("id:details:status:tooltip");
  expect(app.texts()).toContain("Change the status");
  expect(app.texts()).toContain("S");
});

test("no selection and a group row have their own sentences and send no request", async () => {
  const stand = createStandIn({ samples: SAMPLES.filter((s) => s.mine !== true) });
  const none = await openList({ stand, storage: { "issues.view": "mine" }, wait: "id:state:empty" });
  await none.app.waitFor("id:details:empty");
  expect(none.app.texts()).toContain("Select an issue to see it here.");
  none.app.dispose();
  const grouped = createStandIn();
  const { app } = await openList({ stand: grouped, storage: { "issues.view": "all", "issues.layout.all": "status" } });
  await app.waitFor("id:details:group");
  expect(app.shows("id:details:list")).toBe(false);
  expect(grouped.reads).toEqual([]);
  expect(grouped.refreshes).toEqual([]);
});

test("moving to a group row cancels the refresh that runs", async () => {
  const stand = createStandIn({ scripts: { refreshDetails: { kind: "hold" } } });
  const { app } = await openList({ stand, storage: { "issues.view": "all", "issues.layout.all": "status" } });
  await app.press("id:row:100");
  await app.waitUntil(() => stand.refreshes.length === 1);
  await app.press("id:row:status:new:To Do");
  await app.waitUntil(() => stand.calls.cancelDetails === 1);
  expect(app.shows("id:details:group")).toBe(true);
});

test("Enter in the list moves the focus to the details, and j, k and the arrows do not change the selection there", async () => {
  const stand = createStandIn({ details: { "100": desc("100", "Saved text.") } });
  const { app } = await openList({ stand, storage: STORAGE });
  expect(selected(app, ORDER)).toBe("100");
  await app.waitFor("id:hint:details.open");
  await app.keyboard.press("enter");
  await app.waitFor("id:hint:details.back"); // the hint bar follows the focus: the details' actions
  for (const key of ["j", "k", "down", "up"]) await app.keyboard.press(key);
  expect(selected(app, ORDER)).toBe("100");
  await app.keyboard.press("escape");
  await app.waitFor("id:hint:list.next");
  await app.keyboard.press("j");
  expect(selected(app, ORDER)).toBe("120");
});

test("Enter does nothing on a group row, and its hint is not offered", async () => {
  const { app } = await openList({ storage: { "issues.view": "all", "issues.layout.all": "status" } });
  await app.waitFor("id:details:group");
  expect(app.shows("id:hint:details.open")).toBe(false);
  await app.keyboard.press("enter");
  expect(app.shows("id:hint:details.back")).toBe(false);
});

test("Cmd+R starts one full sync and refreshes the open issue once", async () => {
  const stand = createStandIn({ details: { "100": desc("100", "Saved text.") } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitUntil(() => stand.refreshes.length === 1);
  await app.keyboard.press("mod+r");
  await app.waitUntil(() => stand.calls.startSync === 1);
  await app.waitUntil(() => stand.refreshes.filter((r) => r.explicit).length === 1);
  expect(stand.refreshes.filter((r) => r.explicit)).toEqual([{ issueId: "100", explicit: true }]);
  await app.wait(150);
  expect(stand.refreshes.filter((r) => r.explicit).length).toBe(1); // once for each press
});

test("Cmd+R still refreshes the open issue while a full sync runs or is queued, and starts no second sync", async () => {
  const running = sampleStatus({ state: "running", kind: "full", busy: true, manual: true, sidebarText: "Reading APP: 120 issues so far." });
  const queued = sampleStatus({ state: "running", kind: "delta", queued: true, sidebarText: "A full sync is queued. It starts when the running sync ends." });
  for (const status of [running, queued]) {
    const stand = createStandIn({ details: { "100": desc("100", "Saved text.") } });
    const { app } = await openList({ stand, storage: STORAGE });
    await app.waitUntil(() => stand.refreshes.length === 1);
    await stand.setStatus(status);
    await app.waitUntil(() => !app.enabled("id:sync-now")); // the button stays off
    await app.keyboard.press("mod+r");
    await app.waitUntil(() => stand.refreshes.filter((r) => r.explicit).length === 1);
    await app.wait(100);
    expect(stand.calls.startSync).toBe(0);
    app.dispose();
  }
});

test("a refresh of the same issue keeps the scroll position, and a new selection starts at the top", async () => {
  const many = desc("100", "A long description.", { comments: manyComments(60) });
  const stand = createStandIn({ details: { "100": many }, scripts: { refreshDetails: { kind: "answer", value: updated(desc("100", "A long description.", { comments: manyComments(60) })) } } });
  const { app } = await openList({ stand, storage: STORAGE, height: 640, width: 1000 });
  await app.waitFor("id:details:comments-title");
  const top = app.layout("id:details:title")!.y;
  await app.scroll("id:details:list", 900);
  await app.waitUntil(() => !app.shows("id:details:title") || app.layout("id:details:title")!.y < top - 100);
  const probe = ["1010", "1011", "1012", "1013", "1014", "1015", "1016", "1017", "1018"].find((id) => app.shows(`id:details:comment:${id}`))!;
  const before = app.layout(`id:details:comment:${probe}`)!.y;
  await stand.change(SAMPLES); // a new revision: Rust is asked again, and the answer replaces the details
  await app.waitUntil(() => stand.refreshes.length >= 2);
  await app.wait(300);
  expect(Math.abs(app.layout(`id:details:comment:${probe}`)!.y - before)).toBeLessThan(2);
  // Another issue: the pane starts at the top.
  await stand.script("refreshDetails", { kind: "answer", value: updated(desc("120", "A long description.", { comments: manyComments(60) })) });
  await app.press("id:row:120");
  await app.waitFor("id:details:title");
  await app.wait(150);
  expect(Math.abs(app.layout("id:details:title")!.y - top)).toBeLessThan(2);
});

test("many comments build only the rows near the viewport", async () => {
  const stand = createStandIn({ details: { "100": desc("100", "Text.", { comments: manyComments(300) }) } });
  const { app } = await openList({ stand, storage: STORAGE, height: 640, width: 1000 });
  await app.waitFor("id:details:comments-title");
  expect(app.shows("id:details:comment:1299")).toBe(false);
  expect(app.count("id:details:comment:1010")).toBeLessThanOrEqual(1);
});

test("the rich text component turns html, math, alerts and images off, and the options are the ones adf.rs asks for", async () => {
  expect(RICH_TEXT_OPTIONS).toEqual({ html: false, math: false, alerts: false, images: false, links: true, frontmatter: false, mdx: false, streaming: false });
  const markdown = ["<b>tag</b> and $x$ and ![alt text](https://example.test/i.png)", "", "> [!NOTE]", "> a note"].join("\n");
  const stand = createStandIn({ details: { "100": desc("100", markdown) } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitFor("id:details:description:text");
  const shown = texts(app);
  expect(shown).toContain("<b>tag</b>"); // html off: markup stays text
  expect(shown).toContain("$x$"); // math off
  expect(shown).toContain("alt text"); // images off: the alt text shows
  expect(shown).toContain("[!NOTE]"); // alerts off
});

test("a link opens only through openUrl, and only http and https; every other address is dropped", async () => {
  const markdown = "[good](https://example.test/ok) [bad](javascript:alert) [local](file:///etc/hosts) [mail](mailto:a@b.test) [top](#top) [other](http://example.test/path) [phish](https://trusted@evil.test/)";
  const stand = createStandIn({ details: { "100": desc("100", markdown) } });
  const { app, opened } = await openList({ stand, storage: STORAGE });
  await app.waitFor("id:details:description:text");
  for (const label of ["good", "bad", "local", "mail", "top", "other", "phish"]) {
    await app.press(`text:${label}`);
  }
  expect(opened).toEqual(["https://example.test/ok", "http://example.test/path"]);
});

test("the details read in both themes and in the smallest window", async () => {
  for (const colorScheme of ["light", "dark"] as const) {
    const stand = createStandIn({ details: { "100": desc("100", "Saved text.") }, scripts: { refreshDetails: { kind: "answer", value: said("100", "offline", "Jira cannot be reached. Showing the details saved at 09:30.") } } });
    const { app } = await openList({ stand, storage: STORAGE, width: 1000, height: 640, colorScheme });
    await app.waitFor("id:details:notice");
    for (const id of ["details:title", "details:props", "details:description", "details:notice"]) expect(app.shows(`id:${id}`)).toBe(true);
    const pane = app.layout("id:details:list")!;
    expect(pane.x + pane.width).toBeLessThanOrEqual(1000);
    expect(pane.width).toBeGreaterThanOrEqual(280);
    expect(pane.y + pane.height).toBeLessThanOrEqual(640);
    app.dispose();
  }
});
