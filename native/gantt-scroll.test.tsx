// NOT IN THE GATE. The Gantt layers (the selected row's band, the conflict icon and the blocker lines) follow the rows with
// `transform`, and `app.layout` leaves transforms out, so no headless test can see whether they do. This one takes
// screenshots in a real macOS window (there, `layout` leaves the scroll out too, so only the images show it), before and after a scroll by half a row, by a part of a row and by whole rows and a
// part. Look at every image: the band is level with the selected row's name, the conflict icon and the lines are level
// with their rows, and today's line has not moved. Run it from the repository root:
//
//   mkdir -p .nsh/shots
//   scripts/safe-env.sh nsh test --target macos native/gantt-scroll.test.tsx
//
// The images go to `.nsh/shots/`. The data is made up (src/issues/test-app.tsx).

import { expect, open, test } from "nsh/test";

for (const colorScheme of ["light", "dark"] as const) {
  test(`screenshot: the Gantt layers follow the rows, ${colorScheme}`, async () => {
    const window = await open("../src/issues/test-app.tsx", {
      host: { params: { scenario: "list" } },
      storage: { "app.view": "gantt", "gantt.project": "1" },
    });
    await window.setViewport(1280, 500); // short, so that the rows scroll
    await window.setColorScheme(colorScheme);
    await window.waitFor("id:row:100");
    await window.press("id:row:151"); // it has a blocker line and a conflict
    await window.waitFor("id:line:APP-144:APP-151");
    let total = 0;
    const shot = async (name: string) => {
      await window.wait(300);
      expect((await window.screenshot(`.nsh/shots/gantt-scroll-${colorScheme}-${name}.png`)).length).toBeGreaterThan(1000);
    };
    await shot("0");
    for (const step of [18, 10, 54]) {
      await window.scroll("id:list", step);
      total += step;
      await shot(String(total));
    }
  });
}
