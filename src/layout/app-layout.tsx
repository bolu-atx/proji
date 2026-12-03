import { colorScheme, Text, View } from "nsh";
import type { JSX } from "nsh/types";
import type { RequestUse } from "jira";

import { appActions } from "../app-actions";
import { loadOverrides } from "../shortcuts/overrides";
import { loadColorScheme } from "../color-scheme-state";
import { HintBar } from "../hint-bar";
import { loadHintBar } from "../hint-bar-state";
import type { FindHost } from "../find/find-host";
import { PaletteHost } from "../palette/host";
import { createLayers } from "../palette/layers";
import { HELP_ACTION_ID, paletteActions } from "../palette/palette-actions";
import type { Action, Context, Layer } from "../shortcuts/action";
import { bindShortcuts, type Shortcuts } from "../shortcuts/bind";
import type { SetupControls } from "../setup/setup-actions";
import { Icon } from "../ui/icon";
import { IconButton } from "../ui/icon-button";
import { Pane, PaneGroup } from "../ui/pane-group";
import { AppTitleBar } from "../ui/title-bar";
import { createLayout, type Layout } from "./layout-state";
import { NO_VIEW } from "./sidebar-choice";
import { PaneBody } from "./pane-body";
import { Rail, type RailView } from "./rail";
import { DETAILS, MAIN_MIN, SIDEBAR } from "./sizes";

/** The window's layout: the title bar, the rail, the sidebar, the main area, the details pane and
 * the hint bar. It also makes the action list's layout actions and binds the keys. A window shows
 * one. `views` are the views that work (none yet), `currentView` the one that shows, and
 * `mainContext` the action context of the main area (its view's). `actions` are the actions of the
 * views. `setup` adds the setup action. `sidebar`, `details` and the main area are what the panes
 * show: `main` builds the main area from the shortcuts (a button runs an action by ID), `children`
 * is a main area that needs none. */
export function AppLayout(props: {
  views: readonly RailView[];
  /** Views at the bottom of the rail (Settings). */
  footerViews?: readonly RailView[];
  currentView: () => string | null;
  mainContext: () => Context;
  /** The context while the details pane has the focus. Default `details`. A view with a focus place inside the pane (the
   * relationships of story 4.2) says so here. */
  detailsContext?: () => Context;
  /** Called once with the function that gives the context that has the focus now. */
  onContext?: (context: () => Context) => void;
  actions?: readonly Action[];
  /** The find window (stories 6.1 and 6.2): its actions and the window. It opens as a layer, like the palette. */
  find?: FindHost;
  /** More dialogs over the window, such as the change screens (stories 8.1 to 8.3). They are layers: the caller gives their layer in `layer`. */
  overlay?: (shortcuts: Shortcuts) => JSX.Element;
  /** The layer that a view's open menu makes, if any. Read again when it changes. The layer of
   * the palette or the help comes before it. */
  layer?: () => Layer | null;
  /** A layer above every other one, also the palette, the help and the find window: the question before quitting (story 8.10). */
  /** Gets the layer that has the keys now (the quit question, the palette, a menu…), or `null`. A pointer
   * gesture that opens a menu (a card drag) asks it, so it never opens a second layer. */
  onLayer?: (layer: () => Layer | null) => void;
  topLayer?: () => Layer | null;
  setup?: SetupControls;
  /** The project that the view on screen shows, at the left of the title bar. */
  projectName?: () => string | null;
  /** The name of the person who is signed in, at the right of the title bar. */
  accountName?: () => string | null;
  /** While changes go to a real Jira site: Rust's short words, such as `Real changes: APP` (story 8.6). */
  realBadge?: () => string | null;
  /** The numbers of the request light at the bottom of the rail (story 6.5). */
  requestUse?: () => RequestUse | null;
  /** Whether the details pane shows. Default: always. */
  detailsShown?: () => boolean;
  /** Whether a view starts with its sidebar hidden, given the width of the panes together. */
  sidebarHiddenAtStart?: (view: string, groupWidth: number) => boolean;
  /** How the saved sidebar choices are read (default: NSH `Storage`). Only the layout test app gives it. */
  readItem?: (key: string) => Promise<string | null>;
  main?: (shortcuts: Shortcuts, focusMain: () => void, layout: Layout) => JSX.Element;
  sidebar?: JSX.Element;
  details?: JSX.Element;
  /** A sidebar or details pane that needs the shortcuts (to run an action by ID) and the way to move
   * the focus to the main area. Instead of `sidebar` and `details`. */
  sidebarOf?: (shortcuts: Shortcuts, focusMain: () => void, layout: Layout) => JSX.Element;
  detailsOf?: (shortcuts: Shortcuts, focusMain: () => void, layout: Layout) => JSX.Element;
  children?: JSX.Element;
}) {
  const layout = createLayout({
    viewKey: () => props.currentView() ?? NO_VIEW,
    knownViews: [NO_VIEW, ...props.views.map((view) => view.id), ...(props.footerViews ?? []).map((view) => view.id)],
    mainContext: props.mainContext,
    detailsShown: props.detailsShown,
    sidebarHiddenAtStart: props.sidebarHiddenAtStart,
    readItem: props.readItem,
    detailsContext: props.detailsContext,
  });
  props.onContext?.(layout.context);
  const layers = createLayers(layout.context);
  const actions: readonly Action[] = [...appActions(layout.controls, props.setup), ...paletteActions(layers.controls), ...(props.find?.actions(layers) ?? []), ...(props.actions ?? [])];
  // The question before quitting first, then the palette, the help or the find window, then the menus of the view.
  const topLayer = () => props.topLayer?.() ?? layers.layer() ?? props.layer?.() ?? null;
  props.onLayer?.(topLayer);
  const shortcuts = bindShortcuts({
    actions,
    context: layout.context,
    layer: topLayer,
  });
  loadHintBar();
  void loadOverrides();
  void loadColorScheme();

  return (
    <View testID="root" class="flex-1 bg-background">
      <AppTitleBar>
        <View onFocusIn={layout.otherFocused} class="flex-row items-center">
          <IconButton
            testID="sidebar-toggle"
            icon="panel-left"
            label={shortcuts.labelOf("sidebar.toggle")}
            keys={shortcuts.keyOf("sidebar.toggle")}
            selected={layout.sidebarShown()}
            onPress={() => shortcuts.run("sidebar.toggle")}
          />
        </View>
        {/* Plain text, with no press handler and no tooltip: a press on it must still move the window. */}
        <Text testID="title-project" class="min-w-0 flex-1 truncate text-[13px] font-medium text-foreground">
          {props.projectName?.() ?? ""}
        </Text>
        {/* Plain text too: it says in words, not only by color, that changes go to a real site. */}
        <If when={props.realBadge?.()}>
          {(badge) => <Text testID="title-real" class="shrink-0 pr-3 text-xs font-medium text-warning">{badge()}</Text>}
        </If>
        {/* The icon is what a press shows: the sun for light, the moon for dark. */}
        <View onFocusIn={layout.otherFocused} class="flex-row items-center">
          <IconButton
            testID="color-scheme-toggle"
            icon={colorScheme() === "dark" ? "sun" : "moon"}
            label={shortcuts.labelOf("colorScheme.toggle")}
            onPress={() => shortcuts.run("colorScheme.toggle")}
          />
        </View>
        <If when={props.accountName?.()}>
          {(name) => (
            <View testID="title-account" accessible role="group" accessibilityLabel={`Signed in as ${name()}`} class="max-w-64 min-w-0 flex-row items-center gap-2">
              <Icon name="user" tone="muted" />
              <Text class="min-w-0 shrink truncate text-xs text-muted-foreground">{name()}</Text>
            </View>
          )}
        </If>
      </AppTitleBar>
      <View class="flex-1 flex-row">
        <Rail views={props.views} footer={props.footerViews} requestUse={props.requestUse} current={props.currentView} shortcuts={shortcuts} onFocusIn={layout.otherFocused} />
        <PaneGroup onWidth={layout.setGroupWidth}>
          <Pane
            testID="pane:sidebar"
            size={layout.sidebarWidth()}
            minSize={SIDEBAR.min}
            maxSize={layout.sidebarMax()}
            fixed
            visible={layout.sidebarShown()}
            onResize={layout.setSidebarWidth}
            class="bg-sidebar"
          >
            <PaneBody pane="sidebar" label="Sidebar" layout={layout} sidebar>
              {props.sidebarOf === undefined ? props.sidebar : props.sidebarOf(shortcuts, layout.focusMain, layout)}
            </PaneBody>
          </Pane>
          <Pane testID="pane:main" minSize={MAIN_MIN} class="bg-background">
            <PaneBody pane="main" label="Main" layout={layout}>
              {props.main === undefined ? props.children : props.main(shortcuts, layout.focusMain, layout)}
            </PaneBody>
          </Pane>
          <Pane
            testID="pane:details"
            size={layout.detailsWidth()}
            minSize={DETAILS.min}
            maxSize={layout.detailsMax()}
            fixed
            visible={layout.detailsShown()}
            onResize={layout.setDetailsWidth}
            class="bg-background"
          >
            <PaneBody pane="details" label="Details" layout={layout}>
              {props.detailsOf === undefined ? props.details : props.detailsOf(shortcuts, layout.focusMain, layout)}
            </PaneBody>
          </Pane>
        </PaneGroup>
      </View>
      <View onFocusIn={layout.otherFocused}>
        <HintBar
          shortcuts={shortcuts}
          help={{ id: HELP_ACTION_ID, label: shortcuts.labelOf(HELP_ACTION_ID), keys: shortcuts.keyOf(HELP_ACTION_ID), onPress: () => shortcuts.run(HELP_ACTION_ID) }}
        />
      </View>
      <PaletteHost actions={shortcuts.actions()} layers={layers} shortcuts={shortcuts} />
      {props.find?.overlay(layers, shortcuts)}
      {props.overlay?.(shortcuts)}
    </View>
  );
}
