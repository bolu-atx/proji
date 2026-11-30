// Updates while the list is on screen: the selection follows the issue ID, a gone issue gets Rust's
// replacement, and the first visible row stays in place without scrolling to the selection.
// A headless driver cannot make trackpad momentum: the rule "never
// scroll while the user scrolls" is checked in the probe (probes/list) and by hand (see the report).

import { expect, test } from "nsh/test";

import { createStandInClient } from "./bridge-client";
import { SAMPLES, type Sample } from "./sample-data";
import { openList, selected } from "./test-driver";

const STORAGE = { "issues.view": "all", "issues.layout.all": "status" };

/** Many made-up issues in the status layout: a long list that scrolls. */
function many(count: number, firstDay = 1): Sample[] {
  return Array.from({ length: count }, (_, n) => ({
    id: String(1000 + n),
    key: `BIG-${n + 1}`,
    title: `Made-up issue number ${n + 1}`,
    status: "To Do",
    category: "new" as const,
    project: "1" as const,
    day: firstDay + (n % 28),
  }));
}

test("the selection follows its issue when the rows change order, and a gone issue gets a nearby row", async () => {
  const stand = createStandInClient();
  const { app } = await openList({ stand, storage: { "issues.view": "all", "issues.layout.all": "tree" } });
  await app.press("id:row:142");
  // An older issue arrives: every row below moves, the selection stays on 142.
  await stand.change([...SAMPLES, { id: "5", key: "APP-5", title: "An older root issue", status: "To Do", category: "new", project: "1", day: 1 }]);
  await app.waitFor("id:row:5");
  expect(app.accessibility("id:row:142")?.selected).toBe(true);
  // 142 leaves the view (and its two children with it): Rust's replacement is selected.
  await stand.change(SAMPLES.filter((s) => !["142", "143", "144"].includes(s.id)));
  await app.waitUntil(() => !app.shows("id:row:142"));
  const now = stand.queries[stand.queries.length - 1]!;
  expect(now.selected).toBe("142"); // the read asked about the issue that was selected
  expect(selected(app, SAMPLES.map((s) => s.id))).not.toBeNull();
});

test("a background update keeps the first visible row where it is, and does not scroll to the selection", async () => {
  const stand = createStandInClient({ samples: many(300) });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.scroll("id:list", 1800);
  // The first visible issue row after the scroll.
  const visible = () =>
    many(300)
      .map((s) => s.id)
      .filter((id) => app.shows(`id:row:${id}`) && (app.layout(`id:row:${id}`)?.y ?? -1) >= (app.layout("id:list")?.y ?? 0))
      .sort((a, b) => (app.layout(`id:row:${a}`)?.y ?? 0) - (app.layout(`id:row:${b}`)?.y ?? 0));
  const anchor = visible()[0]!;
  const before = app.layout(`id:row:${anchor}`)!.y;
  // Twelve older issues arrive above it.
  await stand.change([...many(300), ...many(12, 1).map((s, n) => ({ ...s, id: String(500 + n), key: `OLD-${n}`, day: 1 }))]);
  await app.waitUntil(() => app.shows("id:row:status:new:To Do"));
  await app.waitUntil(() => stand.queries.length >= 2);
  // The selected row (the first one) is far above: the update must not have scrolled to it.
  expect(app.shows(`id:row:${anchor}`)).toBe(true);
  expect(Math.abs((app.layout(`id:row:${anchor}`)?.y ?? 1e9) - before)).toBeLessThanOrEqual(2);
});
