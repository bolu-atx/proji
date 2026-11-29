// NSH keeps one overscan viewport each side (core/list.rs:88,1967), plus at most
// two sticky headers (1980). For these 360pt steps the desired window stays three
// screens. Allow a further screen of recycled spare cells and two boundary rows:
// 4 * ceil(728 / 32) + 2 + 2 = 96. 32 is the shortest row height, 728 the viewport.
// Count real treeitem nodes, including spares, never the stale accessibility snapshot.
import { expect, test } from "nsh/test";
import { VARIANTS, openProbe } from "./driver";

for (const variant of VARIANTS) {
  test(`${variant}: long scrolls down and back up keep a bounded row pool`, async () => {
    const app = await openProbe(variant);
    await app.wait(400);
    const container = variant === "nsh-tree" ? "id:tree" : "id:list";
    const limit = 4 * Math.ceil((800 - 44 - 28) / 32) + 4;
    const counts: number[] = [];
    for (const direction of [1, -1]) {
      for (let step = 0; step < 16; step++) {
        await app.scroll(container, direction * 360);
        const kept = app.count("role:treeitem");
        counts.push(kept);
        expect(kept).toBeGreaterThan(0);
        expect(kept).toBeLessThanOrEqual(limit);
      }
    }
    console.log(`ROW_POOL ${JSON.stringify({variant, limit, counts})}`);
  }, 120_000);
}
