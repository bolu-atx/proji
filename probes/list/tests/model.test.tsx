import { expect, open, test } from "nsh/test";
import { WINDOW } from "./driver";
test("Rust and TSX models agree on all 5,000 row IDs, layouts, orders, expansion and updates", async () => {
  const app = await open("./model/Parity.tsx", WINDOW);
  expect(app.texts()).toContain("36 model comparisons passed");
});

test("TSX update preserves the actual unchanged objects without mutating the old array", async () => {
  const app = await open("./model/Identity.tsx", WINDOW);
  expect(app.texts()).toContain("Update identity passed");
});
