// The real App.tsx. Its other window tests are in `src/start/window.test.tsx`: a stand-in session cannot cross into
// the real App.tsx (NSH makes JSON of it).

import { expect, test } from "nsh/test";

import { openRealApp } from "./src/setup/open-app";

// NSH only warns when it ignores a theme file with the wrong structure.
test("applies theme.json in light and dark", async () => {
  for (const [colorScheme, background] of [["light", "#ffffffff"], ["dark", "#101113ff"]] as const) {
    const app = await openRealApp("./App.tsx", { colorScheme });
    expect(app.viewStyle("id:root")?.backgroundColor).toBe(background);
  }
});
