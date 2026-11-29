// Outside the gate: the headless driver cannot make real trackpad scrolling. A macOS test window
// scrolls the List many times while real Rust batches arrive every 250 ms. It checks that the
// app sent no scroll command in the middle of the scrolling. It does not make trackpad momentum:
// check that by hand in the packaged probe.
// CARGO_NET_OFFLINE=true nsh test --target macos probes/list/native/background-scroll.test.tsx
import { expect, open, test } from "nsh/test";

test("scrolling many times while batches arrive is never interrupted by a scroll command", async () => {
  const app = await open("./BackgroundScroll.tsx", { platform: "macos", width: 1280, height: 800 });
  await app.waitFor("text:ready");
  for (let n = 1; n <= 12; n++) await app.scroll("id:list", (n % 10) * 150 + n * 20);
  await app.press("id:report");
  const text = app.texts().find((t) => t.startsWith("report ")) ?? "";
  console.log(`SCROLL_REPORT ${text}`);
  expect(text).toMatch(/users[1-9]\d* /);
  expect(text).toMatch(/ during0 /);
  expect(Number(/ r(\d+)$/.exec(text)?.[1])).toBeGreaterThan(2);
});
