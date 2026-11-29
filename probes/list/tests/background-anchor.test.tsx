import { expect, open, test } from "nsh/test";

test("List can restore a moved partially visible first row by ID and pixel offset", async () => {
  const app = await open("./background/Anchor.tsx", { platform: "macos", width: 1280, height: 800 });
  await app.scroll("id:list", 1087);
  const before = app.layout("id:issue-30");
  expect(before).not.toBeNull();
  await app.press("Move anchor");
  console.log(app.texts().find((t) => t.startsWith("{\"id\"")));
  const after = app.layout("id:issue-30");
  expect(after).not.toBeNull();
  expect(after?.y).toBe(before?.y);
});
