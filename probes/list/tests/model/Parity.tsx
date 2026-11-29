// Test-only boundary: reads IDs from the actual Rust model and compares actual TSX code.
import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Fixture, ModelTest } from "list-native";
import { buildTree, flatten, groupByStatus, parentIds, type OrderMode } from "../../src/model";

function Parity() {
  let checked = 0;
  for (const round of [0, 1, 2]) {
    const original = Fixture.issues(1);
    const changes = new Map((round ? Fixture.updates(1, round) : []).map((r) => [r.id, r]));
    const issues = original.map((r) => changes.get(r.id) ?? r);
    for (const order of ["key", "reverse", "shuffle"] as OrderMode[]) {
      const tree = buildTree(issues, order);
      for (const layout of ["tree", "status"]) for (const closed of [false, true]) {
        const rows = layout === "tree" ? flatten(tree.roots, closed ? new Set() : new Set(parentIds(tree))) : groupByStatus(issues, tree, order, closed ? new Set(issues.map((r) => r.status)) : new Set());
        const expected = ModelTest.rowIds(1, layout, order, closed, round);
        if (JSON.stringify(rows.map((r) => r.id)) !== JSON.stringify(expected)) throw new Error(`model mismatch ${round}/${order}/${layout}/${closed}`);
        checked++;
      }
    }
    const changed = issues.filter((r, i) => r !== original[i]);
    if (changed.length !== (round ? 100 : 0)) throw new Error("wrong replacement count");
    if (round && JSON.stringify(Fixture.updates(1, round)) !== JSON.stringify(Fixture.updates(1, round))) throw new Error("non-repeatable update");
  }
  return <View><Text>{`${checked} model comparisons passed`}</Text></View>;
}
mount(() => <Window id="main">{Parity}</Window>);
