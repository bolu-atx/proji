// What the screens do with a queued change (story 8.10): each menu closes at once, and nothing waits for Jira. The queue itself is
// Rust's (`ext/jira/tests/changes_queue.rs`).

import { expect, test } from "nsh/test";

import { createAssigneeMenu } from "./assignee-state";
import { createLabelsMenu } from "./labels-state";
import { accepted, answeredLate } from "./menu-context";
import { answer } from "./stand-in";
import { createStatusMenu } from "./status-state";
import { fixture, hold, settleAll } from "./test-support";

const TARGET = { id: "100", key: "APP-1" };
const queued = (issueId: string) => answer(issueId, "queued", "Saved. It will be sent soon", "You can keep working.");

test("only a change that is made or queued is accepted", () => {
  for (const kind of ["done", "queued"] as const) expect(accepted({ kind })).toBe(true);
  for (const kind of ["rejected", "notSent", "unclear", "needsConfirmation", "notMade", "closed"] as const) expect(accepted({ kind })).toBe(false);
});

test("a queued status change closes the menu and is said once", async () => {
  const { ctx, record } = fixture({ changeStatus: queued });
  const menu = createStatusMenu(ctx);
  menu.open(TARGET);
  await settleAll();
  await menu.choose("21");
  expect(record.closes).toBe(1);
  expect(record.answers.map((one) => one.kind)).toEqual(["queued"]);
  expect(menu.spent()).toBe(false);
});

test("a queued assignee change closes the menu", async () => {
  const { ctx, record } = fixture({ assign: queued });
  const menu = createAssigneeMenu(ctx);
  menu.open(TARGET);
  await settleAll();
  await menu.chooseMe();
  expect(record.closes).toBe(1);
  expect(record.answers.map((one) => one.kind)).toEqual(["queued"]);
});

test("a queued label change closes the menu", async () => {
  const { ctx, record } = fixture({ changeLabel: queued });
  const menu = createLabelsMenu(ctx);
  menu.open(TARGET);
  await settleAll();
  await menu.choose("urgent");
  expect(record.closes).toBe(1);
  expect(record.answers.map((one) => one.kind)).toEqual(["queued"]);
});

test("an answer that could not be queued keeps the menu open with its reason", async () => {
  const { ctx, record } = fixture({ assign: (id) => answer(id, "notSent", "The change could not be saved", "Nothing was sent.") });
  const menu = createAssigneeMenu(ctx);
  menu.open(TARGET);
  await settleAll();
  await menu.chooseMe();
  expect(record.closes).toBe(0);
  expect(menu.result()?.title).toBe("The change could not be saved");
});

test("a queued answer after its menu closed is said once", async () => {
  const late = hold<ReturnType<typeof answer>>();
  const { ctx, record } = fixture({ assign: () => late.promise });
  const menu = createAssigneeMenu(ctx);
  menu.open(TARGET);
  await settleAll();
  const sent = menu.chooseMe();
  menu.closed();
  late.resolve(queued("100"));
  await sent;
  expect(record.answers.map((one) => one.kind)).toEqual(["queued"]);
  expect(record.said).toEqual([]);
  answeredLate(ctx, answer("100", "rejected", "Jira said no", "Nothing changed."));
  expect(record.said).toEqual(["Jira said no. Nothing changed."]);
});
