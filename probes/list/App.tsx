// The list probe: 5,000 fake issues as a tree and as a status list, to test whether NSH can show
// them fast enough. It is a technical test, not the final list. See docs/relationships.md.

import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";

import { bindKeys, hint } from "./src/keybindings";
import { Probe } from "list-native";

import { runScripted } from "./src/perf/run";
import { issues, items, layout, load, loadError, treeImpl } from "./src/state";
import { Toolbar } from "./src/toolbar";
import { RowList } from "./src/views/RowList";
import { TreeView } from "./src/views/TreeView";

function Notice(props: { testID: string; message: () => string; action: string; onPress: () => void }) {
  return (
    <View class="flex-1 items-center justify-center gap-3" testID={props.testID}>
      <Text class="text-sm text-foreground">{props.message()}</Text>
      <View class="h-7 justify-center rounded-md border border-input px-3" role="button" testID={`${props.testID}-action`} onPress={props.onPress}>
        <Text class="text-xs font-medium text-foreground">{props.action}</Text>
      </View>
    </View>
  );
}

function Rows() {
  return (
    <If when={layout() === "tree"} else={<RowList layout="status" />}>
      <If when={treeImpl() === "nsh-tree"} else={<RowList layout="tree" />}>
        <TreeView />
      </If>
    </If>
  );
}

function App() {
  load();
  bindKeys();
  // A scripted measurement run starts when `PROJI_PROBE_RUN` is set. Wait for the first frames.
  const config = Probe.config();
  if (config.run) setTimeout(() => runScripted(config), 1500);
  return (
    <View testID="root" class="flex-1 bg-background">
      <Toolbar />
      <View class="flex-1">
        <If
          when={loadError() === null}
          else={<Notice testID="error" message={() => `Could not load the issues: ${loadError()}`} action="Try again" onPress={load} />}
        >
          <If
            when={issues().length > 0 && items().length > 0}
            else={<Notice testID="empty" message={() => "No issues to show."} action="Load fake issues" onPress={load} />}
          >
            <Rows />
          </If>
        </If>
      </View>
      <View class="h-7 flex-row items-center gap-4 border-t border-border px-4">
        <Text class="text-xs text-muted-foreground" testID="hints">
          {`J/K or arrows: move   ←/→: close/open   Space: toggle   ${hint("layout.toggle")}: layout   ${hint("order.cycle")}: reorder`}
        </Text>
      </View>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
