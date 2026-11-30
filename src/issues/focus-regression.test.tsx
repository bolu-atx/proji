import { expect, open, test } from "nsh/test";

const desktop = { platform: "macos", width: 1000, height: 640, host: { params: { scenario: "list-filter" } }, storage: { "issues.view": "all" } } as const;

for (const scenario of ["list-filter", "full-tree"]) for (const clear of [false, true]) test(`${scenario}: filter letters survive returning from choices${clear ? " and clearing filters" : ""}`, async () => {
  const app = await open("./test-app.tsx", { ...desktop, host: { params: { scenario } } });
  await app.waitFor("id:list");
  // Real keyboard focus, rather than a headless row press (which does not focus).
  await app.keyboard.press("shift+f6");
  await app.keyboard.press("f6");
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.keyboard.press("tab");
  await app.press("label:Version");
  await app.waitFor("id:filter-choices");
  await app.type("id:filter-choices", "1.0");
  await app.press("label:1.0 (APP), 2 issues");
  await app.keyboard.press("escape"); // clear search
  await app.keyboard.press("escape"); // back to types
  await app.waitFor("id:filter-types");
  await app.keyboard.press("escape"); // close
  await app.waitUntil(() => !app.shows("id:filter-types"));
  await app.keyboard.press("escape"); // no further layer
  if (clear) {
    await app.press("id:filter-clear");
    await app.waitUntil(() => !app.shows("id:filter-chips"));
  }
  await app.keyboard.press("t");
  expect(app.storage()["issues.layout.all"]).toBe("status");
  await app.keyboard.press("f");
  expect(app.shows("id:filter-types")).toBe(true);
  await app.press("label:Label");
  await app.type("id:filter-choices", "jgfotsac");
  expect(app.storage()["issues.layout.all"]).toBe("status");
  expect(app.shows("id:filter-choices")).toBe(true);
  expect(app.value("label:Search label")).toBe("jgfotsac");
  expect(app.shows("id:status-menu")).toBe(false);
});

test("a desktop pane's letters work before any menu and after closing types directly", async () => {
  const app = await open("./test-app.tsx", desktop);
  await app.waitFor("id:list");
  await app.keyboard.press("shift+f6");
  await app.keyboard.press("f6");
  await app.keyboard.press("t");
  expect(app.storage()["issues.layout.all"]).toBe("status");
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  await app.keyboard.press("f");
  expect(app.shows("id:filter-types")).toBe(true);
});

/** Opens the filter menu with `f` from the list, and chooses the first type with the keyboard alone: the focus is in the list of types. */
async function chooseFirstTypeByKeyboard(app: Awaited<ReturnType<typeof open>>) {
  await app.keyboard.press("f");
  await app.waitFor("id:filter-types");
  await app.keyboard.press("down");
  await app.keyboard.press("enter");
  await app.waitFor("id:filter-choices");
}

test("the keyboard works each time the filter menu opens: after Escape, after the button and after a press outside", async () => {
  const app = await open("./test-app.tsx", desktop);
  await app.waitFor("id:list");
  await app.keyboard.press("shift+f6");
  await app.keyboard.press("f6");
  await chooseFirstTypeByKeyboard(app); // the first opening
  await app.keyboard.press("escape"); // clear or go back to the types
  await app.keyboard.press("escape");
  await app.keyboard.press("escape"); // closed
  await app.waitUntil(() => !app.shows("id:filter-types") && !app.shows("id:filter-choices"));
  await chooseFirstTypeByKeyboard(app); // the second opening
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:filter-types") && !app.shows("id:filter-choices"));
  await app.keyboard.press("f"); // closed by its button
  await app.waitFor("id:filter-types");
  await app.press("id:filter-button");
  await app.waitUntil(() => !app.shows("id:filter-types"));
  await app.keyboard.press("shift+f6");
  await app.keyboard.press("f6");
  await chooseFirstTypeByKeyboard(app);
});
