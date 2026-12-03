// Story 8.11: each change says what happened in a toast that every view shows, titled with the issue and what the change asks for. A
// toast closes by itself when the change was taken; an answer that came after its menu closed and was not taken stays until it is
// dismissed. The app runs with the stand-in session (`../issues/bridge-client`).
import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn } from "../issues/bridge-client";
import { openList } from "../issues/test-driver";
import { answer } from "../changes/stand-in";

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const toasts = (app: { count(selector: string): number }) => app.count("role:alert");

const MENUS = [
  { key: "s", row: "label:Start progress", title: "APP-143 → In Progress" },
  { key: "a", row: "label:Ada Lovelace", title: "APP-143 → Ada Lovelace" },
  { key: "l", row: "label:Add the label urgent", title: "APP-143 → Add urgent" },
] as const;

for (const { key, row, title } of MENUS) {
  test(`${key}: a change that was made shows a toast with the issue and the change, and the toast closes by itself`, async () => {
    const { app } = await openList({ stand: createStandIn(), storage: STORAGE });
    await app.press("id:row:143");
    await app.keyboard.press(key);
    await app.waitFor(row);
    await app.press(row);
    await app.waitUntil(() => app.texts().includes(title));
    expect(app.texts()).toContain("Done. The change was made.");
    expect(app.shows("label:Dismiss")).toBe(false); // nothing went wrong: no close button
    await app.waitUntil(() => toasts(app) === 0, { timeout: 8000 });
  });
}

test("a rejected answer that comes after its menu closed stays until it is dismissed", async () => {
  const stand = createStandIn({ scripts: { changeStatus: { kind: "hold" } } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.press("id:row:143");
  await app.keyboard.press("s");
  await app.waitFor("label:Start progress");
  await app.press("label:Start progress");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:status-menu"));
  await stand.release("changeStatus", answer("143", "rejected", "Jira said no", "Nothing changed."));
  await app.waitUntil(() => app.texts().includes("APP-143 → In Progress"));
  expect(app.texts()).toContain("Jira said no. Nothing changed.");
  await app.wait(5000); // longer than a toast that closes by itself
  expect(toasts(app)).toBe(1);
  await app.press("label:Dismiss");
  await app.waitUntil(() => toasts(app) === 0);
});
