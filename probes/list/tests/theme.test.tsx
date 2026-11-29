import { expect, open, test } from "nsh/test";

test("probe theme", async () => {
  for (const [colorScheme, background] of [["light", "#ffffffff"], ["dark", "#101113ff"]] as const) {
    const app = await open("../App.tsx", { platform: "macos", width: 1280, height: 800, colorScheme });
    expect(app.viewStyle("id:root")?.backgroundColor).toBe(background);
  }
});
