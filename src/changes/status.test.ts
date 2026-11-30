// The status menu's state (story 8.1) with a stand-in for Rust. The rules are Rust's (ext/jira/src/sync/engine/writes_actions.rs and its tests): these
// check what TSX owns: the order of the calls, the kept issue ID, old lists, double presses and the states. NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";
import type { AllowedChanges, WriteAnswer } from "jira";

import { answer } from "./stand-in";
import { createStatusMenu } from "./status-state";
import { fixture, hold, settleAll } from "./test-support";

const subject = { id: "142", key: "APP-142" };

test("the menu loads the list, shows loading first, and a choice sends the list number and the change ID of the row", async () => {
  const gate = hold<AllowedChanges>();
  const { stand, ctx, record } = fixture({ allowed: () => gate.promise });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  expect(menu.phase()).toBe("loading");
  gate.resolve({ issueId: "142", list: 7, currentStatusId: "1", text: null, changes: [{ id: "21", name: "Start", toId: "2", toName: "In Progress", canChoose: true, openInJira: false }] });
  await settleAll();
  expect(menu.phase()).toBe("ready");
  await menu.choose("21");
  expect(stand.calls.filter((c) => c.name === "changeStatus")).toEqual([{ name: "changeStatus", issueId: "142", list: 7, changeId: "21" }]);
  expect(record.closes).toBe(1); // done closes the menu
  expect(record.answers.length).toBe(1);
});

test("a change that cannot be chosen sends nothing, and one that needs Jira opens the issue in Jira", async () => {
  const { stand, ctx, record } = fixture();
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  await settleAll();
  await menu.choose("41"); // the made-up row that needs Jira
  expect(record.opened).toEqual(["APP-142"]);
  expect(stand.names()).not.toContain("changeStatus");
  const blocked = fixture({
    allowed: () => ({ issueId: "142", list: 1, text: null, changes: [{ id: "9", name: "No", toId: "9", toName: "No", canChoose: false, openInJira: false, reason: "Not allowed." }] }),
  });
  const closed = createStatusMenu(blocked.ctx);
  closed.open(subject);
  await settleAll();
  await closed.choose("9");
  expect(blocked.stand.names()).not.toContain("changeStatus");
});

test("a second press while a choice runs is ignored", async () => {
  const gate = hold<WriteAnswer>();
  const { stand, ctx } = fixture({ changeStatus: () => gate.promise });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  await settleAll();
  const first = menu.choose("21");
  void menu.choose("31");
  void menu.choose("21");
  expect(stand.calls.filter((c) => c.name === "changeStatus").length).toBe(1);
  gate.resolve(answer("142", "done"));
  await first;
});

test("an old list answer says so in Rust's words, the list loads again, and no choice is sent by itself", async () => {
  let lists = 0;
  const { stand, ctx } = fixture({
    allowed: (issueId) => ({ issueId, list: ++lists, currentStatusId: "1", text: null, changes: [{ id: "21", name: "Start", toId: "2", toName: "In Progress", canChoose: true, openInJira: false }] }),
    changeStatus: (issueId) => answer(issueId, "notSent", "The list of changes is out of date", "Open the list again and choose again. Nothing was sent."),
  });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  await settleAll();
  await menu.choose("21");
  await settleAll();
  expect(menu.result()?.title).toBe("The list of changes is out of date");
  // Rust's words for why nothing was sent still show after the reload.
  expect(menu.result()?.whatToDo).toBe("Open the list again and choose again. Nothing was sent.");
  expect(menu.choosing()).toBe(false);
  expect(stand.calls.filter((c) => c.name === "allowedStatusChanges").length).toBe(2); // read again
  expect(menu.list()?.list).toBe(2); // the new number
  expect(stand.calls.filter((c) => c.name === "changeStatus").length).toBe(1); // never a second choice by itself
});

test("a late list for another issue or a closed menu is dropped", async () => {
  const gate = hold<AllowedChanges>();
  const { ctx } = fixture({ allowed: () => gate.promise });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  menu.closed();
  gate.resolve({ issueId: "142", list: 1, text: null, changes: [] });
  await settleAll();
  expect(menu.list()).toBeNull();
  menu.open({ id: "143", key: "APP-143" });
  expect(menu.subject()?.id).toBe("143");
});

test("a real site shows Rust's words, calls nothing, and offers nothing", async () => {
  const { stand, ctx } = fixture({ available: { available: false, text: "Changes to Jira are not available yet. Open the issue in Jira to change it." } });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.phase()).toBe("unavailable");
  expect(menu.text()).toContain("not available");
  expect(stand.calls).toEqual([]);
  await menu.choose("21");
  expect(stand.calls).toEqual([]);
});

test("an answer with unavailable true shows its words and nothing can be chosen after it", async () => {
  const { ctx } = fixture({ changeStatus: (issueId) => answer(issueId, "notSent", "Changes to Jira are not available yet", "Open the issue in Jira.", { unavailable: true }) });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  await settleAll();
  await menu.choose("21");
  expect(menu.phase()).toBe("unavailable");
  expect(menu.text()).toContain("not available");
});

test("a failed read is a state with the problem, and reading again is a read, never a choice", async () => {
  let fail = true;
  const { stand, ctx } = fixture({
    allowed: (issueId) => {
      if (fail) throw new Error("Jira could not be read.");
      return { issueId, list: 1, text: null, changes: [] };
    },
  });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  await settleAll();
  expect(menu.phase()).toBe("failed");
  expect(menu.text()).toBe("Jira could not be read.");
  fail = false;
  menu.reload();
  await settleAll();
  expect(menu.phase()).toBe("ready");
  expect(stand.names()).not.toContain("changeStatus");
});

test("a reload while a choice runs never leaves the menu choosing forever", async () => {
  const gate = hold<WriteAnswer>();
  const { stand, ctx } = fixture({
    allowed: (issueId) => ({ issueId, list: 1, currentStatusId: "1", text: null, changes: [{ id: "21", name: "Start", toId: "2", toName: "In Progress", canChoose: true, openInJira: false }] }),
    changeStatus: () => gate.promise,
  });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  await settleAll();
  const choosing = menu.choose("21");
  expect(menu.choosing()).toBe(true);
  menu.reload(); // a new read takes the number the choice worked with
  gate.resolve(answer("142", "done"));
  await choosing;
  await settleAll();
  expect(menu.choosing()).toBe(false); // no choice is stuck disabled
  expect(menu.phase()).toBe("ready"); // the reloaded list is on screen, with no second choice sent
  expect(stand.calls.filter((c) => c.name === "changeStatus").length).toBe(1);
  expect(stand.calls.filter((c) => c.name === "allowedStatusChanges").length).toBe(2);
});

test("after a choice raced by a reload, the window still hears the answer", async () => {
  const gate = hold<WriteAnswer>();
  const { ctx, record } = fixture({
    allowed: (issueId) => ({ issueId, list: 1, currentStatusId: "1", text: null, changes: [{ id: "21", name: "Start", toId: "2", toName: "In Progress", canChoose: true, openInJira: false }] }),
    changeStatus: () => gate.promise,
  });
  const menu = createStatusMenu(ctx);
  menu.open(subject);
  await settleAll();
  const choosing = menu.choose("21");
  menu.reload();
  gate.resolve(answer("142", "done", "The status changed", "Nothing more."));
  await choosing;
  expect(record.answers.length).toBe(1);
  expect(record.answers[0]?.kind).toBe("done");
});
