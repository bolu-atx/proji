// The probe's own "Background updates" action: off by default, and the same from the button,
// the keyboard and the palette. The typing input keeps its text across the switch.

import { expect, test } from "nsh/test";

import { openProbe } from "./driver";

test("background updates are off by default and the button turns them on and off", async () => {
  const app = await openProbe("flat-list");
  expect(app.texts().some((t) => t.startsWith("Updates off"))).toBe(true);
  expect(app.count("id:background-status")).toBe(0);
  await app.type("id:typing", "kept");
  await app.press("id:background-toggle");
  await app.waitFor("text:/^running r1$/");
  expect(app.texts().some((t) => t.startsWith("Updates on"))).toBe(true);
  await app.press("id:background-toggle");
  await app.waitFor("text:/^Updates off/");
  expect(app.count("id:background-status")).toBe(0);
});

test("the keyboard shortcut and the palette run the same action", async () => {
  const app = await openProbe("flat-list");
  await app.keyboard.press("alt+b");
  await app.waitFor("text:/^running r1$/");
  await app.keyboard.press("alt+b");
  await app.waitFor("text:/^Updates off/");
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Probe commands");
  await app.type("text:Find a command", "Background");
  await app.keyboard.press("enter");
  await app.waitFor("text:/^running r1$/");
});
