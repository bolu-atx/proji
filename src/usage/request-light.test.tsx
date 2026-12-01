// The request light (story 6.5) in the real app with a stand-in session. Every word and the light are Rust's (`usage.rs`, with Rust
// tests). These tests check where it is, how it shows, and that it follows Rust.

import { expect, test } from "nsh/test";
import type { RequestUse } from "jira";

import { createStandIn, openPlanning } from "../boards/bridge-driver";

const LAMPS = ["ok", "near", "limited"] as const;

const use = (level: RequestUse["level"], word: string, lines: string[]): RequestUse => ({ level, word, lines, name: `Jira requests: ${word}. ${lines.join(". ")}.` });
const OK = use("ok", "OK", ["Not near Jira's rate limit", "Last minute: 3 requests", "Last hour: 240 requests", "Issues 200 · Boards 40", "Least left in the last minute: 348 of 350"]);
const NEAR = use("near", "Near", ["Near Jira's rate limit", "Last minute: 90 requests", "Last hour: 400 requests"]);
const LIMITED = use("limited", "Limited", ["Jira is limiting requests", "Jira asked proji to wait: 2 min left", "Last minute: 0 requests"]);

/** The lamps that are on. */
const lit = (app: { shows: (id: string) => boolean }) => LAMPS.filter((lamp) => app.shows(`id:request-light:${lamp}:on`));

test("there are three lamps, green, yellow and red from the left: one is on, or none without data", async () => {
  const none = use("noData", "No data", ["No requests to Jira yet"]);
  for (const value of [none, OK, NEAR, LIMITED]) {
    const { app } = await openPlanning({ stand: createStandIn({ requestUse: value }) });
    const lamps = LAMPS.map((lamp) => app.layout(`id:request-light:${lamp}`)!);
    expect(lamps[0]!.x + lamps[0]!.width).toBeLessThan(lamps[1]!.x);
    expect(lamps[1]!.x + lamps[1]!.width).toBeLessThan(lamps[2]!.x);
    expect(new Set(lamps.map((lamp) => lamp.y)).size).toBe(1);
    expect(lit(app)).toEqual(value.level === "noData" ? [] : [value.level]);
    expect(app.texts()).toContain(value.word);
    app.dispose();
  }
});

test("the light is at the bottom of the rail, below Settings, with a word and not only a color", async () => {
  for (const [value, size] of [[OK, undefined], [LIMITED, { platform: "macos", width: 1000, height: 640 }]] as const) {
    const { app } = await openPlanning({ stand: createStandIn({ requestUse: value }), ...(size === undefined ? {} : { size }) });
    const rail = app.layout("id:rail")!;
    const light = app.layout("id:request-light")!;
    const settings = app.layout("id:rail:settings")!;
    expect(light.y).toBeGreaterThan(settings.y + settings.height - 1);
    expect(light.x).toBeGreaterThanOrEqual(rail.x);
    expect(light.x + light.width).toBeLessThanOrEqual(rail.x + rail.width);
    expect(light.y + light.height).toBeLessThanOrEqual(rail.y + rail.height);
    expect(rail.width).toBe(64);
    expect(lit(app)).toEqual([value.level]);
    expect(app.texts()).toContain(value.word);
    expect(app.accessibility("id:request-light")?.name).toBe(value.name);
    app.dispose();
  }
});

test("the pointer shows the numbers, and so does the keyboard focus", async () => {
  const { app } = await openPlanning({ stand: createStandIn({ requestUse: OK }) });
  expect(app.shows("id:request-light:tooltip")).toBe(false);
  await app.hover("id:request-light");
  await app.waitFor("id:request-light:tooltip");
  for (const line of OK.lines) expect(app.texts()).toContain(line);
  app.dispose();

  const keys = await openPlanning({ stand: createStandIn({ requestUse: NEAR }) });
  // It is the stop of Tab right after Settings. The focus starts in the main area, so the rail comes late.
  for (let i = 0; i < 60 && !keys.app.shows("id:rail:settings:tooltip"); i++) await keys.app.keyboard.press("tab");
  expect(keys.app.shows("id:rail:settings:tooltip")).toBe(true);
  await keys.app.keyboard.press("tab");
  expect(keys.app.shows("id:rail:settings:tooltip")).toBe(false);
  expect(keys.app.shows("id:request-light:tooltip")).toBe(true);
  for (const line of NEAR.lines) expect(keys.app.texts()).toContain(line);
});

test("the light and the open tooltip follow Rust, and nothing is sent for it", async () => {
  const { app, stand } = await openPlanning({ stand: createStandIn({ requestUse: OK }) });
  await app.hover("id:request-light");
  await app.waitFor("id:request-light:tooltip");
  const calls = { ...stand.calls };
  for (const next of [NEAR, LIMITED, OK]) {
    await stand.setRequestUse(next);
    await app.waitUntil(() => lit(app).join() === next.level);
    expect(app.shows("id:request-light:tooltip")).toBe(true);
    for (const line of next.lines) expect(app.texts()).toContain(line);
    expect(app.accessibility("id:request-light")?.name).toBe(next.name);
  }
  expect(app.texts()).not.toContain("Jira asked proji to wait: 2 min left");
  expect({ ...stand.calls }).toEqual(calls);
});
