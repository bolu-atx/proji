// Outside the gate: headless ignores arbitrary input selection; macOS passed this example.
// CARGO_NET_OFFLINE=true nsh test --target macos probes/list/native/input-selection.test.tsx
import { expect, open, test } from "nsh/test";

test("an input replaces its selected range before any background update", async () => {
  const app=await open("./InputSelection.tsx", {platform:"macos", width:1280,height:800});
  await app.press("id:replace");
  console.log(`INPUT_SELECTION ${JSON.stringify(app.texts())}`);
  expect(app.texts()).toContain("value: abXfghi");
});
