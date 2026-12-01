// Who decides when the person asks to close the window. The window does not close by itself, so each request must close it or reach a guard.

import { expect, test } from "nsh/test";

import { createCloseGuard } from "./close-guard";

function make() {
  const did: string[] = [];
  return { did, guard: createCloseGuard(() => void did.push("close")) };
}

test("with no guard, and after the guard is gone, the window closes at once", () => {
  const { did, guard } = make();
  guard.asked();
  expect(did).toEqual(["close"]);
  const remove = guard.guardClose(() => void did.push("asked"));
  guard.asked();
  expect(did).toEqual(["close", "asked"]);
  remove();
  guard.asked();
  expect(did).toEqual(["close", "asked", "close"]);
});

test("a guard gets the way to close, and one that throws never keeps the window open", () => {
  const { did, guard } = make();
  guard.guardClose((close) => close());
  guard.asked();
  expect(did).toEqual(["close"]);
  guard.guardClose(() => {
    throw new Error("broken");
  });
  guard.asked();
  expect(did).toEqual(["close", "close"]);
});

test("old content never takes away the guard of newer content", () => {
  const { did, guard } = make();
  const removeOld = guard.guardClose(() => void did.push("old"));
  guard.guardClose(() => void did.push("new"));
  removeOld();
  guard.asked();
  expect(did).toEqual(["new"]);
});
