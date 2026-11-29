// Headless geometry parity, not a visual/screenshot check. Both use the current TSX presets.
import { expect, test } from "nsh/test";
import { TINY, openProbe, withIssues, rowSelector } from "./driver";
for (const [tsx, rust] of [["flat-list", "rust-list"], ["status", "rust-status"]] as const) {
  test(`${rust}: row content has the same measured geometry as ${tsx}`, async () => {
    const a = await openProbe(tsx, withIssues(TINY));
    const b = await openProbe(rust, withIssues(TINY));
    for (const text of ["Epic one", "Story under one", "Task under two", "Another story under one", "A story with no parent", "1/2", "To Do"]) {
      if (text === "1/2" && tsx === "status" || text === "To Do" && tsx === "flat-list") continue;
      const x = a.layout(`text:${text}`);
      const y = b.layout(`text:${text}`);
      expect(x).not.toBeNull();
      expect(y).not.toBeNull();
      for (const field of ["x", "y", "width", "height"] as const) expect(y?.[field]).toBe(x?.[field]);
    }
  });
}

test("Rust empty notice fills the same viewport as TSX", async () => {
  const a = await openProbe("flat-list", withIssues([]));
  const b = await openProbe("rust-list", withIssues([]));
  const x = a.layout("id:empty");
  const y = b.layout("id:empty");
  expect(x).not.toBeNull(); expect(y).not.toBeNull();
  for (const field of ["x", "y", "width", "height"] as const) expect(y?.[field]).toBe(x?.[field]);
});

test("Rust status headers keep the same background as TSX on hover", async () => {
  const a = await openProbe("status", withIssues(TINY));
  const b = await openProbe("rust-status", withIssues(TINY));
  const x = rowSelector(a, "status:To Do");
  const y = rowSelector(b, "status:To Do");
  await a.hover(x);
  await b.hover(y);
  expect(b.viewStyle(y)?.backgroundColor).toBe(a.viewStyle(x)?.backgroundColor);
});
