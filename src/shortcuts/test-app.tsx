// A test-only app for the shortcut tests. App.tsx never imports it. It gives the shortcut code
// its own action list, with sequences, several contexts, several keys for one action, disabled
// actions, a pane key that replaces a global key, `Cmd+1`, `Cmd+\`, a dialog and a text input.
//
// A test changes a key with `open`'s `host.params`: `{ keys: { "row.next": ["n"] } }`. The system-wide keys (story 6.9) go to a
// stand-in for macOS: it lists the keys it holds, a button presses each, and `host.params.refuse` lists the keys it refuses.

import { host, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Dialog, Input, Tree } from "nsh/base";

import { HINT_BAR_ACTION } from "../app-actions";
import { HintBar } from "../hint-bar";
import { loadHintBar } from "../hint-bar-state";
import type { Action, Context } from "./action";
import { bindShortcuts } from "./bind";
import { loadOverrides } from "./overrides";
import type { SystemKeys } from "./system-wide";

const context = signal<Context>("global");
const dialogOpen = signal(false);
const selected = signal(false);
const last = signal("none");
const count = signal(0);
const typed = signal("");
const treeSelected = signal("none");
const tails = signal(0);

const override = host.params["keys"];
const refuse = Array.isArray(host.params["refuse"]) ? host.params["refuse"].map(String) : [];

/** The stand-in for macOS's global keys. */
const held = signal<readonly string[]>([]);
const presses = new Map<string, () => void>();
const SYSTEM_KEYS: SystemKeys = {
  register(key, onPress) {
    if (refuse.includes(key)) return Promise.resolve(false);
    presses.set(key, onPress);
    held.set([...held().filter((one) => one !== key), key]);
    return Promise.resolve(true);
  },
  unregister(key) {
    presses.delete(key);
    held.set(held().filter((one) => one !== key));
  },
};
/** An action that records that it ran. A test can replace its keys. Its keys beat a focused `Tree`
 * (`overFocused`), unless it says otherwise. */
function act(id: string, label: string, keys: string[], at: Context | Context[], extra: Partial<Action> = {}): Action {
  const replaced = typeof override === "object" && override !== null && !Array.isArray(override) ? override[id] : undefined;
  return {
    id,
    label,
    group: "Test",
    keys: Array.isArray(replaced) ? replaced.map(String) : keys,
    contexts: Array.isArray(at) ? at : [at],
    overFocused: true,
    run: () => {
      last.set(id);
      count.update((n) => n + 1);
    },
    ...extra,
  };
}

const ACTIONS: readonly Action[] = [
  HINT_BAR_ACTION,
  act("view.issues", "Go to Issues", ["mod+1"], "global"),
  act("sidebar.toggle", "Show or hide the sidebar", ["mod+\\"], "global"),
  act("palette.open", "Open command palette", ["mod+k"], "global"),
  act("help.show", "Show keyboard shortcuts", ["shift+/"], "global"),
  act("search.open", "Search issues", ["/"], "global"),
  act("go.mine", "Go to My Issues", ["g i"], "global"),
  act("go.all", "Go to All Issues", ["g a"], "global"),
  act("go.timeline", "Go to the project timeline", ["mod+4", "g t"], "global"),
  act("theme.toggle", "Switch theme", ["t"], "global"),
  act("note.add", "Add a note", [], "global"),
  act("press.shiftSpace", "Press with Shift+Space", ["shift+space"], "global"),
  act("press.shiftEnter", "Press with Shift+Enter", ["shift+enter"], "global", { forFocus: true }),
  act("zoom.in", "Zoom in", ["z i"], "global", { enabled: selected }),
  act("zoom.out", "Zoom out", ["z o"], "global", { enabled: selected }),
  act("win.a", "Window A", ["w a"], "global", { enabled: selected }),
  act("win.b", "Window B", ["w b"], "global"),
  act("dialog.open", "Open dialog", ["d"], "global", {
    run: () => {
      last.set("dialog.open");
      count.update((n) => n + 1);
      dialogOpen.set(true);
    },
  }),
  act("row.next", "Next row", ["j", "down"], "list", { repeat: true }),
  act("issue.archive", "Archive issue", ["e"], "list", { enabled: selected }),
  act("issue.copyKey", "Copy issue key", ["mod+shift+c"], "list", { enabled: selected }),
  act("layout.switch", "Switch layout", ["t"], "list", { replacesGlobal: true }),
  act("row.previous", "Previous row", ["k", "up"], "list", { repeat: true, overFocused: false }),
  act("row.open", "Open issue", ["enter"], "list"),
  act("row.toggle", "Collapse or expand row", ["space"], "list"),
  act("issue.openJira", "Open in Jira", ["o"], ["list", "sprint"]),
  act("pane.jump", "Jump in the list", ["g x"], "list"),
  act("pane.back", "Go back", ["escape"], "list"),
  act("card.next", "Next card", ["j", "down"], "sprint", { repeat: true, overFocused: false }),
  act("dialog.accept", "Accept dialog", ["y"], "dialog"),
  act("find.anywhere", "Find from any app", ["ctrl+alt+j"], "global", { systemWide: true }),
];

/** One button for each action that the mouse or the palette would run by ID. */
function RunButtons(props: { prefix: string; run: (id: string) => void }) {
  return (
    <View class="flex-row flex-wrap gap-2">
      <Each of={["row.next", "dialog.accept", "help.show", "note.add", "theme.toggle"]} key={(id) => id}>
        {(id) => (
          <Button testID={`${props.prefix}:${id()}`} onPress={() => props.run(id())}>
            <Text class="text-xs text-foreground">{`Run ${id()}`}</Text>
          </Button>
        )}
      </Each>
    </View>
  );
}

/** One button for each key the stand-in for macOS holds: a press of it in another app. */
function SystemPresses(props: { prefix: string }) {
  return (
    <Each of={held()} key={(key) => key}>
      {(key) => (
        <Button testID={`${props.prefix}:${key()}`} onPress={() => presses.get(key())?.()}>
          <Text class="text-xs text-foreground">{`Press ${key()} in another app`}</Text>
        </Button>
      )}
    </Each>
  );
}

function Screen() {
  const shortcuts = bindShortcuts({
    actions: ACTIONS,
    context,
    layer: () => (dialogOpen() ? { id: "dialog", allow: ["help.show"] } : null),
    systemKeys: SYSTEM_KEYS,
  });
  loadHintBar();
  void loadOverrides();
  const enterPane = (pane: Context) => () => context.set(pane);

  return (
    <View testID="root" class="flex-1 bg-background">
      <View class="flex-1 gap-2 p-4">
        <Text testID="last-run" class="text-xs text-foreground">{last()}</Text>
        <Text testID="run-count" class="text-xs text-foreground">{`${count()}`}</Text>
        <Text testID="context" class="text-xs text-foreground">{context()}</Text>
        <Text testID="system-held" class="text-xs text-foreground">{`held ${held().join(",")}`}</Text>
        <Text testID="system-refused" class="text-xs text-foreground">{`refused ${[...shortcuts.refused()].join(",")}`}</Text>
        <View testID="list-pane" onFocusIn={enterPane("list")}>
          <Text class="text-xs text-foreground">List pane</Text>
          <Tree
            testID="tree"
            accessibilityLabel="Rows"
            items={[{ id: "a", label: "Alpha" }, { id: "b", label: "Bravo" }, { id: "c", label: "Charlie" }]}
            onSelectedChange={(e) => treeSelected.set(e.selected)}
            itemClass="px-2 text-xs text-foreground focus-visible:outline-2 focus-visible:outline-ring"
          />
          <Text testID="tree-selected" class="text-xs text-foreground">{`row ${treeSelected()}`}</Text>
        </View>
        <View testID="sprint-pane" onFocusIn={enterPane("sprint")}>
          <Button testID="sprint-button" class="focus-visible:outline-2 focus-visible:outline-ring"><Text class="text-xs text-foreground">Sprint pane</Text></Button>
        </View>
        <View onFocusIn={enterPane("global")} class="gap-2">
          <Input
            testID="typing-input"
            value={typed()}
            onChange={(e) => typed.set(e.value)}
            onFocus={() => shortcuts.cancelSequence()}
            placeholder="Type here"
            class="rounded-md border border-input bg-background px-2 py-1 text-xs text-foreground focus-visible:outline-2 focus-visible:outline-ring"
          />
          <Button testID="tail-button" onPress={() => tails.update((n) => n + 1)} class="focus-visible:outline-2 focus-visible:outline-ring"><Text class="text-xs text-foreground">Tail</Text></Button>
          <Text testID="tail-count" class="text-xs text-foreground">{`tail ${tails()}`}</Text>
        </View>
        <Button testID="set-sprint" onPress={() => context.set("sprint")}><Text class="text-xs text-foreground">Make Sprint the focused pane</Text></Button>
        <Button testID="toggle-selected" onPress={() => selected.update((s) => !s)}><Text class="text-xs text-foreground">Select or clear an issue</Text></Button>
        <RunButtons prefix="run" run={shortcuts.run} />
        <Button testID="click-dialog" onPress={() => shortcuts.run("dialog.open")}><Text class="text-xs text-foreground">Open dialog with the mouse</Text></Button>
        {/* Last, so that the Tab order of the controls above stays as the tests count it. */}
        <SystemPresses prefix="press-system" />
      </View>
      <HintBar shortcuts={shortcuts} />
      <Dialog
        testID="test-dialog"
        open={dialogOpen()}
        onOpenChange={(e) => dialogOpen.set(e.open)}
        animation="none"
        accessibilityLabel="Test dialog"
        class="m-auto gap-3 rounded-(--radius) border border-border bg-popover p-4"
        backdropClass="bg-background/80"
        backdropTestID="dialog-backdrop"
      >
        <Text class="text-sm text-popover-foreground">Test dialog. Press Esc to close it.</Text>
        <RunButtons prefix="dlg" run={shortcuts.run} />
        <SystemPresses prefix="dlg-press-system" />
        <Button testID="close-dialog" onPress={() => dialogOpen.set(false)}><Text class="text-xs text-foreground">Close</Text></Button>
      </Dialog>
    </View>
  );
}

mount(() => <Window id="main">{() => <Screen />}</Window>);
