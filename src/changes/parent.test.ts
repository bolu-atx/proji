// The parent menu's state (story 8.12) with a stand-in for Rust: the kept issue ID, set and clear, the parent now cannot be chosen, old rows while a
// search loads, late answers, one send, a blocked subtask and a real site.

import { expect, test } from "nsh/test";
import type { ParentChoices, WriteAnswer } from "jira";

import { createParentMenu } from "./parent-state";
import { answer, parentRow } from "./stand-in";
import { fixture, hold, settleAll } from "./test-support";

const subject = { id: "142", key: "APP-142" };
const choices = (query: string, rows: ReturnType<typeof parentRow>[], over: Partial<ParentChoices> = {}): ParentChoices => ({
  issueId: "142",
  query,
  rows,
  more: false,
  blocked: null,
  text: null,
  ...over,
});
const sent = (stand: ReturnType<typeof fixture>["stand"]) => stand.calls.filter((c) => c.name === "changeParent");

test("parent menu: a row sets that parent, No parent clears it, the parent now does nothing, and an accepted answer closes the menu", async () => {
  const { stand, ctx, record } = fixture();
  const menu = createParentMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.rows().map((r) => [r.key, r.current])).toEqual([["No parent", false], ["APP-50", true], ["APP-51", false]]);
  await menu.choose("5000");
  expect(sent(stand)).toEqual([]);
  await menu.choose("5001");
  expect(sent(stand)).toEqual([{ name: "changeParent", issueId: "142", parentId: "5001" }]);
  expect(record.closes).toBe(1);
  menu.open(subject);
  await settleAll();
  await menu.choose("none");
  expect(sent(stand).at(-1)).toEqual({ name: "changeParent", issueId: "142", parentId: null });
});

test("parent menu: while a search loads no old row shows or can be chosen, and a late answer is dropped", async () => {
  const gates = new Map<string, ReturnType<typeof hold<ParentChoices>>>();
  const { stand, ctx } = fixture({
    parents: (_issue, query) => {
      if (query === "") return choices("", [parentRow("5001", "APP-51")]);
      const gate = hold<ParentChoices>();
      gates.set(query, gate);
      return gate.promise;
    },
  });
  const menu = createParentMenu(ctx);
  menu.open(subject);
  await settleAll();
  menu.setQuery("5");
  expect(menu.rows()).toEqual([]);
  await menu.choose("5001"); // gone from the list
  expect(sent(stand)).toEqual([]);
  menu.setQuery("51");
  gates.get("51")!.resolve(choices("51", [parentRow("5001", "APP-51")]));
  await settleAll();
  gates.get("5")!.resolve(choices("5", [parentRow("5000", "APP-50")])); // late
  await settleAll();
  expect(menu.rows().map((r) => r.key)).toEqual(["APP-51"]);
});

test("parent menu: a choice is sent once, and an answer that is not accepted stays in the menu", async () => {
  const gate = hold<WriteAnswer>();
  const { stand, ctx, record } = fixture({ changeParent: () => gate.promise });
  const menu = createParentMenu(ctx);
  menu.open(subject);
  await settleAll();
  const first = menu.choose("5001");
  void menu.choose("5001");
  void menu.choose("none");
  expect(sent(stand).length).toBe(1);
  gate.resolve(answer("142", "rejected", "Jira refused the new parent", "The parent may be at the wrong level."));
  await first;
  expect(menu.result()?.kind).toBe("rejected");
  expect(record.closes).toBe(0);
});

test("parent menu: a subtask shows Rust's reason, offers no row and sends nothing", async () => {
  const { stand, ctx } = fixture({ parents: (_issue, query) => choices(query, [], { blocked: "A subtask keeps its parent here. Jira moves a subtask only with its Move screen." }) });
  const menu = createParentMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.blocked()).toContain("Move screen");
  menu.setQuery("a");
  await menu.choose("none");
  expect(stand.calls.filter((c) => c.name === "parentChoices").length).toBe(1);
  expect(sent(stand)).toEqual([]);
});

test("parent menu: on a real site the menu says so, reads nothing and sends nothing", async () => {
  const { stand, ctx } = fixture({ available: { available: false, text: "Changes to Jira are not available yet." } });
  const menu = createParentMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.unavailable()).toBe(true);
  await menu.choose("5001");
  expect(stand.calls.filter((c) => c.name === "parentChoices" || c.name === "changeParent")).toEqual([]);
});
