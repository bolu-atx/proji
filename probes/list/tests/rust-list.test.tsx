import { expect, open, test } from "nsh/test";
import { openProbe, rowCount, rowNumber, selected, expectInView, pressTimes, withIssues, WINDOW, rowSelector, arrowSelector } from "./driver";

test("Rust list: commands, mouse, hierarchy, selection and layout", async () => {
  const app = await openProbe();
  await app.press("id:impl-rust");
  expect(rowCount(app)).toBe(5000);
  expect(selected(app)).toBe("10000");
  await app.keyboard.press("j");
  expect(rowNumber(app)).toBe(2);
  const id = selected(app);
  await app.press(arrowSelector(app, "10000"));
  expect(selected(app)).toBe("10000");
  expect(rowCount(app)).toBeLessThan(4500);
  await app.keyboard.press("right");
  expect(rowCount(app)).toBe(5000);
  await app.press(rowSelector(app, id));
  expect(selected(app)).toBe(id);
  await app.keyboard.press("t");
  expect(rowCount(app)).toBe(5005);
  expect(selected(app)).toBe(id);
  await app.keyboard.press("alt+r");
  expect(selected(app)).toBe(id);
  expectInView(app, id);
  await app.press("id:update-100");
  expect(selected(app)).toBe(id);
  expectInView(app, id);
});

test("Rust list: scrolling down and up keeps selection visible", async () => {
  const app = await openProbe();
  await app.press("id:impl-rust");
  await pressTimes(app, "j", 80);
  expectInView(app, selected(app));
  await pressTimes(app, "k", 80);
  expect(selected(app)).toBe("10000");
  expectInView(app, selected(app));
}, 120_000);

for (const [dataset, message] of [[[], "No issues to show."], ["bad", "Could not load the issues: probe error dataset"]] as const) {
  test(`Rust list: ${message}`, async () => {
    const app = await openProbe("rust-list", withIssues(dataset));
    expect(app.texts()).toContain(message);
    expect(rowCount(app)).toBe(0);
    expect(selected(app)).toBe("none");
    for (const key of ["j", "left", "space", "t"]) await app.keyboard.press(key);
    expect(app.texts()).toContain(message);
  });
}

test("Rust first load never requests the TSX issue array", async () => {
  let calls = 0;
  const app = await open("../App.tsx", {
    ...WINDOW,
    modules: { "list-native": { "Fixture.initialVersion": "rust-list", "Fixture.issues": () => { calls++; return []; } } },
  });
  expect(calls).toBe(0);
  expect(rowCount(app)).toBe(5000);
  expect(selected(app)).toBe("10000");
});

test("benchmark Rust entry mounts the real Rust renderer without headless-only options", async () => {
  const app = await open("../bench/Rust.tsx", WINDOW);
  expect(rowCount(app)).toBe(5000);
  expect(app.accessibility("id:list")).toMatchObject({ role: "tree", name: "Issues" });
  expect(app.count("id:rust-row")).toBeGreaterThan(0);
  await app.keyboard.press("j");
  expect(rowNumber(app)).toBe(2);
});
