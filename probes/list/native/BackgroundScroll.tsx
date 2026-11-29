// Native scroll surface: the real store, worker, reader and List, with a 250 ms batch interval.
import { cleanup, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import { scrollTrace } from "../src/anchor";
import { Session, shownRevision } from "../src/background";
import { load } from "../src/state";
import { RowList } from "../src/views/RowList";

function BackgroundScroll() {
  load();
  const session = new Session();
  const status = signal("loading");
  const report = signal("");
  void session.start(250, 100).then(() => status.set("ready"), (e) => status.set(`ERROR ${e}`));
  cleanup(() => { void session.stop().catch(console.error); });
  return <View class="flex-1 bg-background">
    <Button testID="report" onPress={() => {
      // A command sent between two scroll events less than 150 ms apart interrupted the user.
      const trace = scrollTrace();
      let during = 0;
      let users = 0;
      let commands = 0;
      trace.forEach((entry, i) => {
        if (entry.kind === "user") { users++; return; }
        commands++;
        const before = trace.slice(0, i).reverse().find((e) => e.kind === "user");
        const after = trace.slice(i + 1).find((e) => e.kind === "user");
        if (before && after && after.at - before.at < 150) during++;
      });
      report.set(`report users${users} commands${commands} during${during} r${shownRevision()}`);
    }}><Text>Report</Text></Button>
    <Text testID="status">{status()}</Text>
    <Text testID="result">{report()}</Text>
    <View class="flex-1"><RowList layout="tree" /></View>
  </View>;
}
mount(() => <Window id="main">{BackgroundScroll}</Window>);
