// The label menu's state (story 8.5) with a stand-in for Rust: the kept issue ID, add and remove, old rows while a search loads, late answers, one send,
// a typed new label, results that are not done, a failed read and a real site.

import { expect, test } from "nsh/test";
import type { LabelChoices, WriteAnswer } from "jira";

import { createLabelsMenu } from "./labels-state";
import { answer, labelRow } from "./stand-in";
import { fixture, hold, settleAll } from "./test-support";

const subject = { id: "142", key: "APP-142" };
const choices = (query: string, rows: ReturnType<typeof labelRow>[], over: Partial<LabelChoices> = {}): LabelChoices => ({
  issueId: "142",
  query,
  rows,
  more: false,
  newProblem: null,
  text: null,
  ...over,
});
const sent = (stand: ReturnType<typeof fixture>["stand"]) => stand.calls.filter((c) => c.name === "changeLabel");

test("a row on the issue removes that label, another row adds it, and a done answer closes the menu", async () => {
  const { stand, ctx, record } = fixture();
  const menu = createLabelsMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.rows().map((r) => [r.label, r.on])).toEqual([["backend", true], ["frontend", true], ["front-page", false], ["urgent", false]]);
  await menu.choose("frontend");
  expect(sent(stand)).toEqual([{ name: "changeLabel", issueId: "142", label: "frontend", add: false }]);
  expect(record.closes).toBe(1);
  menu.open(subject);
  await settleAll();
  await menu.choose("urgent");
  expect(sent(stand).at(-1)).toEqual({ name: "changeLabel", issueId: "142", label: "urgent", add: true });
});

test("a typed new label is a row, and choosing it adds it", async () => {
  const { stand, ctx } = fixture();
  const menu = createLabelsMenu(ctx);
  menu.open(subject);
  await settleAll();
  menu.setQuery("Q3");
  await settleAll();
  expect(menu.rows()).toEqual([labelRow("Q3", false, { new: true })]);
  await menu.choose("Q3");
  expect(sent(stand)).toEqual([{ name: "changeLabel", issueId: "142", label: "Q3", add: true }]);
});

test("while a search loads no old row shows or can be chosen, and a late answer is dropped", async () => {
  const gates = new Map<string, ReturnType<typeof hold<LabelChoices>>>();
  const { stand, ctx } = fixture({
    labels: (_issue, query) => {
      if (query === "") return choices("", [labelRow("frontend", true)]);
      const gate = hold<LabelChoices>();
      gates.set(query, gate);
      return gate.promise;
    },
  });
  const menu = createLabelsMenu(ctx);
  menu.open(subject);
  await settleAll();
  menu.setQuery("f");
  expect(menu.rows()).toEqual([]);
  expect(menu.loading()).toBe(true);
  await menu.choose("frontend"); // gone from the list
  expect(sent(stand)).toEqual([]);
  menu.setQuery("fr");
  gates.get("fr")!.resolve(choices("fr", [labelRow("new")]));
  await settleAll();
  gates.get("f")!.resolve(choices("f", [labelRow("old")])); // late
  await settleAll();
  expect(menu.rows().map((r) => r.label)).toEqual(["new"]);
});

test("a choice is sent once, and an answer that is not done stays in the menu", async () => {
  const gate = hold<WriteAnswer>();
  const { stand, ctx, record } = fixture({ changeLabel: () => gate.promise });
  const menu = createLabelsMenu(ctx);
  menu.open(subject);
  await settleAll();
  const first = menu.choose("urgent");
  void menu.choose("urgent");
  void menu.choose("frontend");
  expect(sent(stand).length).toBe(1);
  gate.resolve(answer("142", "unclear", "Not known whether the change was made", "Check the issue in Jira."));
  await first;
  expect(menu.result()?.kind).toBe("unclear");
  expect(menu.choosing()).toBe(false);
  expect(record.closes).toBe(0);
});

test("a thrown send is not known, never not sent", async () => {
  const { ctx } = fixture({ changeLabel: () => Promise.reject(new Error("the window closed")) });
  const menu = createLabelsMenu(ctx);
  menu.open(subject);
  await settleAll();
  await menu.choose("urgent");
  expect(menu.result()?.kind).toBe("unclear");
  expect(menu.result()?.whatToDo).toContain("may have reached Jira");
});

test("an answer that comes after the menu closed is said, and does not close the next menu", async () => {
  const gate = hold<WriteAnswer>();
  const { ctx, record } = fixture({ changeLabel: () => gate.promise });
  const menu = createLabelsMenu(ctx);
  menu.open(subject);
  await settleAll();
  const first = menu.choose("urgent");
  menu.closed();
  menu.open({ id: "143", key: "APP-143" });
  gate.resolve(answer("142", "rejected", "The label change was rejected", "Jira said no."));
  await first;
  expect(record.said).toEqual(["The label change was rejected. Jira said no."]);
  expect(record.closes).toBe(0);
  expect(menu.result()).toBe(null);
});

test("Rust's words for a bad new label and for a failed read show", async () => {
  const { ctx } = fixture({
    labels: (_issue, query) => (query === "" ? Promise.reject(new Error("no file")) : choices(query, [], { newProblem: "Jira labels cannot have spaces." })),
  });
  const menu = createLabelsMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.text()).toBe("no file");
  menu.setQuery("two words");
  await settleAll();
  expect(menu.newProblem()).toBe("Jira labels cannot have spaces.");
  expect(menu.text()).toBe(null);
});

test("on a real site the menu says so, reads nothing and sends nothing", async () => {
  const { stand, ctx } = fixture({ available: { available: false, text: "Changes to Jira are not available yet." } });
  const menu = createLabelsMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.unavailable()).toBe(true);
  expect(menu.text()).toBe("Changes to Jira are not available yet.");
  menu.setQuery("a");
  await menu.choose("urgent");
  expect(stand.calls.filter((c) => c.name === "labelChoices" || c.name === "changeLabel")).toEqual([]);
});
