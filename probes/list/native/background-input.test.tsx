// Outside the gate: the headless driver appends text and ignores arbitrary selected ranges.
// CARGO_NET_OFFLINE=true nsh test --target macos probes/list/native/background-input.test.tsx
import { expect, open, test } from "nsh/test";

for (const status of [false, true]) {
  for (const range of [false, true]) {
    test(`${status ? "status" : "tree"}: ${range ? "range" : "middle caret"} survives four real Rust batches`, async () => {
      const app = await open("./BackgroundInput.tsx", {platform:"macos", width:1280, height:800});
      await app.waitFor("text:ready value: abcdefghi");
      if (status) await app.press("id:status");
      await app.press(range ? "id:range" : "id:cursor");
      await app.waitFor(`text:inserted r5 value: ${range ? "abXfghi" : "abXcdefghi"}`);
      expect(app.texts()).toContain(`inserted r5 value: ${range ? "abXfghi" : "abXcdefghi"}`);
    });
  }
}
