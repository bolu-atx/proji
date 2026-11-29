import { mount, Text, untracked } from "nsh";
import { Window } from "nsh/desktop";
import { issues, load, updateIssues } from "../../src/state";
function Identity() {
 return untracked(() => {
  load();
  const before = issues();
  updateIssues();
  const after = issues();
  if (before === after) throw new Error("array changed in place");
  if (after.filter((row, i) => row !== before[i]).length !== 100) throw new Error("unchanged objects were replaced");
  if (before.some((row) => row.title.startsWith("Update "))) throw new Error("old objects mutated");
  return <Text>Update identity passed</Text>;
 });
}
mount(() => <Window id="main">{Identity}</Window>);
