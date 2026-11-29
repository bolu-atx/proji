import { expect, test } from "nsh/test";
import { VARIANTS, expectInView, openProbe, rowCount, selected } from "./driver";

for (const variant of VARIANTS) {
  test(`${variant}: Update 100 changes visible content once and keeps selection and closed rows`, async () => {
    const app = await openProbe(variant);
    const id = selected(app);
    const status = variant === "status" || variant === "rust-status";
    if (!status) await app.keyboard.press("left");
    const count = rowCount(app);
    await app.press("id:update-100");
    expect(selected(app)).toBe(id);
    expect(rowCount(app)).toBe(count);
    expectInView(app, id);
    expect(app.texts().some((t) => t.startsWith("Update 1: "))).toBe(true);
    expect(app.texts().some((t) => t.startsWith("Update 2: "))).toBe(false);
    if (!status) {
      await app.keyboard.press("right");
      expect(rowCount(app)).toBe(5000);
    }
    await app.press("id:update-100");
    expect(selected(app)).toBe(id);
    expectInView(app, id);
    expect(app.texts().some((t) => t.startsWith("Update 2: "))).toBe(true);
  });
}
