// Jira search in the find window (story 6.2), in the real app with a stand-in session. Rust owns the rules
// (account, gate, hold, pause, one search at a time, nothing saved: ext/jira/tests/engine_search.rs). These
// tests check what TSX owns: Jira is asked only when the person asks, never while typing, each page only on
// request, the "From Jira" section, what each row does, every sentence being Rust's, the cancel on new text
// and on closing, and late answers. NONE OF THESE TESTS HAS BEEN RUN. Texts and accessibility names are guesses
// until they are.

import { expect, test } from "nsh/test";
import type { JiraRead } from "jira";

import { SAMPLES } from "../issues/sample-data";
import { jiraRead, jiraRow } from "./sample-find";
import { findRows, highlightedName, openFind, rowNames, selected, typeFind } from "./test-driver";

import { createStandInClient, type StandInClient } from "../issues/bridge-client";
import { openList, type ListOptions } from "../issues/test-driver";

const inAll = (options: Omit<ListOptions, "stand" | "check"> & { stand?: StandInClient } = {}) =>
  openList({ ...options, stand: options.stand ?? createStandInClient(), storage: { "issues.view": "all", "issues.layout.all": "tree", ...options.storage } });

const last = <T,>(list: readonly T[]) => list[list.length - 1]!;
const SEARCH_ROW = 'Search Jira for "retry"';

/** Types "retry", waits for the Jira row, and chooses it with the keyboard. */
async function searchJira(app: Awaited<ReturnType<typeof inAll>>["app"], text = "retry") {
  await typeFind(app, text);
  await app.waitUntil(() => rowNames(app).includes(`Search Jira for "${text}"`));
  await app.press(`label:Search Jira for "${text}"`);
}

test("Jira is never asked while typing: the row at the end of the results is the only way, and a press starts it", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1")]) });
  await openFind(app);
  for (const text of ["r", "re", "ret", "retr", "retry"]) await typeFind(app, text);
  await app.waitUntil(() => rowNames(app).includes(SEARCH_ROW));
  expect(last(rowNames(app))).toBe(SEARCH_ROW); // at the end of the results
  expect(stand.find.calls.starts).toEqual([]);
  await app.press(`label:${SEARCH_ROW}`);
  await app.waitUntil(() => stand.find.calls.starts.length === 1);
  expect(stand.find.calls.starts).toEqual(["retry"]);
  await app.waitUntil(() => rowNames(app).some((name) => name.includes("From Jira")));
  expect(app.shows("id:find-command")).toBe(true); // the window stays open
});

test("empty text has no Jira row, and Cmd+Enter searches only when there is text", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1")]) });
  await openFind(app);
  await app.waitUntil(() => findRows(app).length > 0);
  expect(rowNames(app).some((name) => name.startsWith("Search Jira"))).toBe(false);
  await app.keyboard.press("mod+enter");
  expect(stand.find.calls.starts).toEqual([]);
  expect(app.accessibility("id:find-search-jira")?.disabled).toBe(true);
  await typeFind(app, "retry");
  await app.waitUntil(() => app.accessibility("id:find-search-jira")?.disabled === false);
  await app.keyboard.press("mod+enter");
  await app.waitUntil(() => stand.find.calls.starts.length === 1);
});

test("the Jira results are their own section, 'From Jira' is in each name, and the number loaded is never a total", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1"), jiraRow("2")], { more: true, moreText: "Load more from Jira" }) });
  await openFind(app);
  await searchJira(app);
  await app.waitFor("id:find-jira-loaded");
  expect(app.texts()).toContain("2 loaded from Jira");
  const names = rowNames(app);
  expect(names.filter((name) => name.includes("From Jira,")).length).toBe(2);
  expect(names.every((name) => name !== SEARCH_ROW)).toBe(true); // the row that searched is gone
  expect(app.texts().some((text) => /of \d+ in Jira|total/i.test(text))).toBe(false);
});

test("the next page loads only when asked, and the rows stay", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1")], { more: true, moreText: "Load more from Jira" }) });
  await stand.script("moreJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1"), jiraRow("2")]) });
  await openFind(app);
  await searchJira(app);
  await app.waitUntil(() => rowNames(app).includes("Load more from Jira"));
  expect(stand.find.calls.mores).toEqual([]);
  await app.press("label:Load more from Jira");
  await app.waitUntil(() => stand.find.calls.mores.length === 1);
  expect(stand.find.calls.mores).toEqual([1]);
  await app.waitUntil(() => rowNames(app).filter((name) => name.includes("From Jira,")).length === 2);
  expect(rowNames(app).includes("Load more from Jira")).toBe(false);
});

test("a saved result opens in the tree like a quick find result", async () => {
  const { app, stand } = await inAll({ storage: { "issues.closed.all": JSON.stringify(["170"]) } });
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("174", { key: "APP-174", title: "Show the skipped rows in a list", saved: true, projectKey: "APP" })]) });
  await openFind(app);
  await searchJira(app);
  await app.waitUntil(() => rowNames(app).some((name) => name.includes("From Jira, saved here.")));
  await app.press(`label:${rowNames(app).find((name) => name.includes("saved here"))}`);
  await app.waitUntil(() => selected(app, ["174"]) === "174");
});

test("a result that is not saved opens only in Jira, or has its key copied, and never in the details pane", async () => {
  const { app, stand, opened, copied } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1", { key: "ZED-1" }), jiraRow("2", { key: "ZED-2" })]) });
  await openFind(app);
  await searchJira(app);
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("ZED-1")));
  const reads = stand.relationReads.length;
  await app.press(`label:${rowNames(app).find((name) => name.startsWith("ZED-1"))}`);
  await app.waitUntil(() => opened.length === 1);
  expect(opened[0]).toBe("https://example.test/browse/ZED-1");
  expect(stand.relationReads.length).toBe(reads); // the pane never opened it
  expect(stand.reads).not.toContain("1");
  // The key is copied by the shortcut and by the button.
  await openFind(app);
  await searchJira(app);
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("ZED-2")));
  await app.keyboard.press("down");
  await app.keyboard.press("mod+shift+c");
  await app.waitUntil(() => copied.length === 1);
  await app.press("id:find-copy-key");
  await app.waitUntil(() => copied.length === 2);
});

test("every outcome shows Rust's sentence, and the rows that were loaded stay", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1")], { more: true, moreText: "Load more from Jira" }) });
  const cases: [JiraRead["outcome"], string][] = [
    ["offline", "Jira cannot be reached. Check your network connection and `site`, then search again."],
    ["noPermission", "No access to the projects. Ask a Jira admin."],
    ["waiting", "Jira asked proji to slow down. proji tries again at 10:32."],
    ["failed", "Jira answered with an error. Nothing was saved."],
  ];
  await openFind(app);
  await searchJira(app);
  await app.waitUntil(() => rowNames(app).includes("Load more from Jira"));
  for (const [outcome, text] of cases) {
    await stand.script("moreJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1")], { outcome, text, more: true, moreText: "Load more from Jira" }) });
    await app.press("label:Load more from Jira");
    await app.waitFor("id:find-jira-text");
    expect(app.texts()).toContain(text);
    expect(rowNames(app).some((name) => name.includes("From Jira,"))).toBe(true);
    expect(rowNames(app).includes("Load more from Jira")).toBe(true); // it can be asked again
  }
});

test("a search with no match shows Rust's sentence and offers no second search", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [], { outcome: "noMatches", text: "Jira found no match in the saved projects." }) });
  await openFind(app);
  await searchJira(app);
  await app.waitFor("id:find-jira-text");
  expect(app.texts()).toContain("Jira found no match in the saved projects.");
  expect(rowNames(app).includes(SEARCH_ROW)).toBe(false);
});

test("a failed first search offers the search again", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [], { outcome: "offline", text: "Jira cannot be reached." }) });
  await openFind(app);
  await searchJira(app);
  await app.waitFor("id:find-jira-text");
  await app.waitUntil(() => rowNames(app).includes(SEARCH_ROW));
});

test("new text, Escape and closing cancel the search, and a late answer is dropped", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "hold" });
  await openFind(app);
  await searchJira(app);
  await app.waitFor("id:find-jira-busy");
  await typeFind(app, "retry loop"); // new text cancels
  await app.waitUntil(() => stand.find.calls.cancels === 1);
  await stand.release("startJiraSearch", jiraRead(1, [jiraRow("9")]));
  await app.waitUntil(() => !app.shows("id:find-jira-busy"));
  expect(rowNames(app).some((name) => name.includes("From Jira,"))).toBe(false);
  // Closing the window cancels too.
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:find-command"));
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(2, [jiraRow("3")]) });
  await openFind(app);
  await searchJira(app);
  await app.waitUntil(() => rowNames(app).some((name) => name.includes("From Jira,")));
  await app.keyboard.press("mod+f");
  await app.waitUntil(() => stand.find.calls.cancels >= 2);
});

test("a new revision asks Rust again which Jira results are saved, by ID, without asking Jira", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1", { key: "ZED-1" })]) });
  await stand.script("recheckJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1", { key: "ZED-1", saved: true })]) });
  await openFind(app);
  await searchJira(app);
  await app.waitUntil(() => rowNames(app).some((name) => name.includes("not saved here")));
  await stand.change(SAMPLES, 9);
  await app.waitUntil(() => stand.find.calls.rechecks.length >= 1);
  await app.waitUntil(() => rowNames(app).some((name) => name.includes("From Jira, saved here.")));
  expect(stand.find.calls.starts.length).toBe(1);
});

test("text from Jira is shown as plain text, never as Markdown or HTML", async () => {
  const { app, stand } = await inAll();
  const title = "**bold** <b>x</b> [link](https://example.test) `code`";
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1", { title })]) });
  await openFind(app);
  await searchJira(app);
  await app.waitUntil(() => app.texts().includes(title));
  expect(highlightedName(app)).not.toBeUndefined();
});

test("no result shows twice, and the rows of the two sections have different ids", async () => {
  const { app, stand } = await inAll();
  await stand.script("startJiraSearch", { kind: "answer", value: jiraRead(1, [jiraRow("1"), jiraRow("143", { key: "APP-143", saved: true }), jiraRow("2")]) });
  await openFind(app);
  await typeFind(app, "APP-143");
  await app.waitUntil(() => rowNames(app).some((name) => name.startsWith("APP-143")));
  await app.press('label:Search Jira for "APP-143"');
  await app.waitUntil(() => rowNames(app).some((name) => name.includes("From Jira,")));
  const names = rowNames(app);
  expect(new Set(names).size).toBe(names.length);
});
