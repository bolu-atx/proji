import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Core } from "jira";
import { APP_ACTIONS } from "./src/app-actions";
import { HintBar } from "./src/hint-bar";
import { loadHintBar } from "./src/hint-bar-state";
import { bindShortcuts } from "./src/shortcuts/bind";

function App() {
  // The app has one pane and no layer yet. Panes and dialogs will report theirs here.
  const shortcuts = bindShortcuts({ actions: APP_ACTIONS, context: () => "global", layer: () => null });
  loadHintBar();
  return (
    <View testID="root" class="flex-1 bg-background">
      <View class="flex-1 items-center justify-center">
        <Text testID="core-version" class="text-foreground">{`Core ${Core.version()}`}</Text>
      </View>
      <HintBar shortcuts={shortcuts} />
    </View>
  );
}

// `<App />` is a component boundary. A component passed straight to `<Window>` is built again by
// signal reads (docs/nsh.md, story 1.1).
mount(() => <Window id="main">{() => <App />}</Window>);
