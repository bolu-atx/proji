// A test-only app for the layout tests. App.tsx never imports it. It uses the real `AppLayout` with
// what the real app lacks: four views in the rail (with the keys `Cmd+1` to `Cmd+4`), an action in
// each pane context, a sequence, and one of each shared control in the sidebar.

import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button as PlainButton } from "nsh/base";
import type { ViewRef } from "nsh/types";

import type { Action, Context } from "../shortcuts/action";
import { Button, type ButtonVariant } from "../ui/button";
import { IconButton } from "../ui/icon-button";
import { RailItem } from "../ui/rail-item";
import { MIN_WINDOW } from "./sizes";
import { AppLayout } from "./app-layout";
import type { RailView } from "./rail";
import "../ui/fonts";

const VIEWS: readonly (RailView & { context: Context; key: string })[] = [
  { id: "issues", label: "Issues", icon: "list-checks", actionId: "view.issues", context: "list", key: "mod+1" },
  { id: "planning", label: "Planning", icon: "calendar-range", actionId: "view.planning", context: "planning", key: "mod+2" },
  { id: "sprint", label: "Sprint", icon: "kanban", actionId: "view.sprint", context: "sprint", key: "mod+3" },
  { id: "gantt", label: "Gantt", icon: "chart-gantt", actionId: "view.gantt", context: "timeline", key: "mod+4" },
];

const current = signal<string | null>(null);
const last = signal("none");
const focusCount = signal(0);
const targets: Record<string, ViewRef | undefined> = {};
/** Keeps the view of a shared control, so that a plain button can move the focus into it. */
const keep = (name: string) => (node: ViewRef) => {
  targets[name] = node;
};

const record = (id: string) => () => last.set(id);

const ACTIONS: readonly Action[] = [
  ...VIEWS.map<Action>((view) => ({
    id: view.actionId,
    label: `Go to ${view.label}`,
    group: "View",
    keys: [view.key],
    contexts: ["global"],
    run: () => {
      last.set(view.actionId);
      current.set(view.id);
    },
  })),
  // One plain key in each pane context, to show which context is active.
  ...(["list", "planning", "sprint", "timeline", "details"] as const).map<Action>((context) => ({
    id: `${context}.next`,
    label: `Next in ${context}`,
    group: "Test",
    keys: ["j"],
    contexts: [context],
    overFocused: true,
    run: record(`${context}.next`),
  })),
  { id: "go.mine", label: "Go to My Issues", group: "Test", keys: ["g i"], contexts: ["global"], run: record("go.mine") },
];

const mainContext = (): Context => VIEWS.find((view) => view.id === current())?.context ?? "global";

const VARIANTS: readonly ButtonVariant[] = ["primary", "outline", "ghost", "destructive"];

function Sidebar() {
  return (
    <View class="gap-2 p-2">
      <Each of={VARIANTS} key={(variant) => variant}>
        {(variant) => <Button testID={`button:${variant()}`} variant={variant()} label={`Button ${variant()}`} onPress={record(`button.${variant()}`)} />}
      </Each>
      <Button testID="button:icon" label="With icon" icon="panel-left" onPress={record("button.icon")} />
      <Button testID="button:disabled" label="Disabled" disabled onPress={record("button.disabled")} />
      <IconButton testID="icon-button" icon="kanban" label="Open the board" keys="mod+shift+b" onPress={record("iconButton")} ref={keep("icon")} />
      <Button testID="button:ref" label="Ref target" ref={keep("button")} onPress={record("button.ref")} />
      <RailItem testID="rail-item-alone" icon="list-checks" label="Alone" selected={false} onPress={record("railItem")} ref={keep("rail")} />
      {/* Plain buttons, not shared controls: each moves the focus into a shared control above. */}
      <Each of={["button", "icon", "rail", "main"]} key={(name) => name}>
        {(name) => (
          <PlainButton testID={`focus:${name()}`} onPress={() => { focusCount.update((n) => n + 1); targets[name()]?.focus(); }}>
            <Text class="text-xs text-foreground">{`Focus ${name()}`}</Text>
          </PlainButton>
        )}
      </Each>
    </View>
  );
}

function Screen() {
  return (
    <AppLayout views={VIEWS} currentView={current} mainContext={mainContext} actions={ACTIONS} sidebar={<Sidebar />}>
      <View class="flex-1 items-center justify-center gap-2">
        <Text testID="view-name" class="text-sm text-foreground">{`view: ${current() ?? "none"}`}</Text>
        <Text testID="last-run" class="text-xs text-foreground">{`last: ${last()}`}</Text>
        <Text testID="focus-count" class="text-xs text-foreground">{`pressed: ${focusCount()}`}</Text>
        {/* A focusable view in the main area, so a test can move the focus into this pane. */}
        <View testID="main-target" focusable ref={keep("main")}>
          <Text class="text-xs text-foreground">Main target</Text>
        </View>
      </View>
    </AppLayout>
  );
}

mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <Screen />}
  </Window>
));
