// The assignee menu's state (story 8.2) with a stand-in for Rust: the kept issue ID, pages, late and stale answers, old people while a search loads, inactive
// people, double presses and a real site. NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";
import type { PeoplePage, WriteAnswer } from "jira";

import { createAssigneeMenu, ME, NOBODY } from "./assignee-state";
import { answer, person } from "./stand-in";
import { fixture, hold, settleAll } from "./test-support";

const subject = { id: "142", key: "APP-142" };
const page = (query: string, startAt: number, people: ReturnType<typeof person>[], more = false, over: Partial<PeoplePage> = {}): PeoplePage => ({
  issueId: "142",
  query,
  startAt,
  people,
  hasMore: more,
  nextStart: startAt + people.length,
  stale: false,
  text: null,
  ...over,
});

test("opening searches with empty text, shows Rust's labels, and 'Assign to me', 'Unassign' and a person send the right call", async () => {
  const { stand, ctx, record } = fixture();
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.people().map((p) => p.label)).toEqual(["Ada Lovelace", "Bo Chen"]);
  await menu.chooseMe();
  expect(stand.calls.at(-1)).toEqual({ name: "assignToMe", issueId: "142" });
  expect(record.closes).toBe(1);
  menu.open(subject);
  await settleAll();
  await menu.chooseNobody();
  expect(stand.calls.at(-1)).toEqual({ name: "unassignIssue", issueId: "142" });
  menu.open(subject);
  await settleAll();
  await menu.choosePerson("a2");
  expect(stand.calls.at(-1)).toEqual({ name: "assignIssue", issueId: "142", accountId: "a2" });
  expect([ME, NOBODY]).toEqual(["me", "nobody"]);
});

test("a person who is not active cannot be chosen", async () => {
  const { stand, ctx } = fixture({ people: (_issue, query, start) => page(query, start, [person("a1", "Ada", { selectable: false }), person("a2", "Bo")]) });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  await menu.choosePerson("a1");
  expect(stand.names()).not.toContain("assignIssue");
  await menu.choosePerson("a2");
  expect(stand.names()).toContain("assignIssue");
});

test("a late answer for old text is dropped, and the answer to the newest text shows", async () => {
  const gates = new Map<string, ReturnType<typeof hold<PeoplePage>>>();
  const { ctx } = fixture({
    people: (_issue, query) => {
      if (query === "") return page("", 0, []);
      const gate = hold<PeoplePage>();
      gates.set(query, gate);
      return gate.promise;
    },
  });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  menu.setQuery("a");
  menu.setQuery("ab");
  gates.get("ab")!.resolve(page("ab", 0, [person("n", "New")]));
  await settleAll();
  gates.get("a")!.resolve(page("a", 0, [person("o", "Old")])); // late
  await settleAll();
  expect(menu.people().map((p) => p.label)).toEqual(["New"]);
});

test("a stale answer is dropped", async () => {
  const { ctx } = fixture({ people: (_issue, query, start) => (query === "x" ? page("x", start, [], false, { stale: true }) : page(query, start, [person("a", "Ada")])) });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  menu.setQuery("x");
  await settleAll();
  expect(menu.people()).toEqual([]);
  expect(menu.loading()).toBe(false);
});

test("while a search loads, the old people are gone and nobody can be chosen for the new text", async () => {
  const gate = hold<PeoplePage>();
  const { stand, ctx } = fixture({ people: (_issue, query, start) => (query === "z" ? gate.promise : page(query, start, [person("a", "Ada")])) });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.people().length).toBe(1);
  menu.setQuery("z");
  expect(menu.people()).toEqual([]);
  expect(menu.loading()).toBe(true);
  await menu.choosePerson("a"); // the old person: not in the list, so nothing is sent
  expect(stand.names()).not.toContain("assignIssue");
  gate.resolve(page("z", 0, [person("b", "Zed")]));
  await settleAll();
  expect(menu.people().map((p) => p.accountId)).toEqual(["b"]);
});

test("more loads the next page from nextStart and appends it, and typing meanwhile drops it", async () => {
  const gate = hold<PeoplePage>();
  const { stand, ctx } = fixture({
    people: (_issue, query, start) => {
      if (start === 0) return page(query, 0, [person("a", "Ada")], true, { nextStart: 50 });
      return gate.promise;
    },
  });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.hasMore()).toBe(true);
  menu.more();
  expect(stand.calls.at(-1)).toEqual({ name: "searchPeople", issueId: "142", query: "", startAt: 50 });
  menu.setQuery("q"); // new text: the page that was loading is dropped
  gate.resolve(page("", 50, [person("late", "Late")]));
  await settleAll();
  expect(menu.people().some((p) => p.accountId === "late")).toBe(false);
});

test("a second press while a choice runs is ignored, and only done closes the menu", async () => {
  const gate = hold<WriteAnswer>();
  const { stand, ctx, record } = fixture({ assign: () => gate.promise });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  const first = menu.chooseMe();
  void menu.chooseMe();
  void menu.chooseNobody();
  expect(stand.calls.filter((c) => c.name === "assignToMe" || c.name === "unassignIssue").length).toBe(1);
  gate.resolve(answer("142", "unclear", "Not known whether it was made", "Check it later."));
  await first;
  expect(record.closes).toBe(0);
  expect(menu.result()?.kind).toBe("unclear");
});

test("a real site shows Rust's words and offers nothing", async () => {
  const { stand, ctx } = fixture({ available: { available: false, text: "Changes to Jira are not available yet." } });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.unavailable()).toBe(true);
  expect(menu.text()).toContain("not available");
  await menu.chooseMe();
  menu.setQuery("a");
  expect(stand.calls).toEqual([]);
});

test("typing while a choice is being sent never leaves the choices disabled, and the answer still shows", async () => {
  const gate = hold<WriteAnswer>();
  const { stand, ctx, record } = fixture({ assign: () => gate.promise });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  const first = menu.chooseMe();
  menu.setQuery("bo");
  await settleAll();
  void menu.chooseMe(); // still being sent: nothing
  gate.resolve(answer("142", "rejected", "Jira said no", "Nothing changed."));
  await first;
  expect(menu.choosing()).toBe(false);
  expect(menu.result()?.kind).toBe("rejected");
  expect(record.said).toEqual([]);
  expect(stand.calls.filter((c) => c.name === "assignToMe").length).toBe(1);
});

test("an answer or an error after the menu closed is said, and never touches a menu opened later", async () => {
  for (const kind of ["unclear", "rejected", "notSent"] as const) {
    const gate = hold<WriteAnswer>();
    const { ctx, record } = fixture({ assign: () => gate.promise });
    const menu = createAssigneeMenu(ctx);
    menu.open(subject);
    await settleAll();
    const first = menu.chooseMe();
    menu.closed();
    menu.open({ id: "143", key: "APP-143" });
    await settleAll();
    gate.resolve(answer("142", kind, "A title", "What to do."));
    await first;
    expect(record.said).toEqual([kind === "unclear" ? "A title. What to do. “Show the open changes” has this change." : "A title. What to do."]);
    expect(record.answers.length).toBe(1); // the views read again
    expect(menu.result()).toBe(null);
  }
  const gate = hold<WriteAnswer>();
  const { ctx, record } = fixture({ assign: () => gate.promise });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  const first = menu.chooseMe();
  menu.closed();
  gate.reject(new Error("the test server broke"));
  await first;
  expect(record.said.length).toBe(1);
  expect(record.said[0]).toContain("The result is not known");
});

test("with no open session nothing is sent, and the words never say that the result is not known", async () => {
  const { ctx } = fixture();
  let here = true;
  const menu = createAssigneeMenu({ ...ctx, session: () => (here ? ctx.session() : null) });
  menu.open(subject);
  await settleAll();
  here = false;
  await menu.chooseMe();
  expect(menu.text()).toBe("The saved issues are not open.");
  expect(menu.choosing()).toBe(false);
});

test("the words for an unknown result stay when the person types again", async () => {
  const gate = hold<WriteAnswer>();
  const { ctx } = fixture({ assign: () => gate.promise });
  const menu = createAssigneeMenu(ctx);
  menu.open(subject);
  await settleAll();
  const first = menu.chooseMe();
  gate.reject(new Error("The test server broke."));
  await first;
  menu.setQuery("bo");
  await settleAll();
  expect(menu.result()?.kind).toBe("unclear");
  expect(menu.result()?.whatToDo).toContain("The result is not known");
});
