// The app's views in their window: one `Session` for the window, the layout, the actions, and the setup
// check. `App.tsx` and the test app both use it: they differ only in how the session opens.
//
// Two views, the Issues list and the project timeline (Gantt). The session and the sync belong to the window:
// `createIssues` opens the session and starts the sync schedule ONCE, and the timeline's state uses that
// session (`issues.session`). A view switch is a signal: it opens nothing, waits for nothing and starts no sync.
// Each view keeps its own state in its own object, so it is as the person left it when they come back.
// The action list has each shared action once (the tree, filter, details and issue actions): the window
// runs it on the view that shows.
//
// Startup (docs/architecture.md): the store opens and the saved issues show without waiting for
// the network or for the setup check. Then `startSyncing` starts Rust's schedule: the launch sync
// (full if one is due, else a delta), then deltas and full syncs by themselves. The sync checks the settings and the token itself. The setup check
// runs only when Rust says a setup problem is in the way (`attention.setup`: no or bad settings, no
// or bad token) and there are no saved issues to show, or when the person asks. So the settings are not checked twice at startup.

import { cleanup, computed, effect, openUrl, signal, untracked } from "nsh";
import type { Report } from "jira";

import { findHost } from "../find/find-host";
import { createFind } from "../find/find-state";
import { AppLayout } from "../layout/app-layout";
import type { RailView } from "../layout/rail";
import { loadLastView, saveLastView } from "../layout/view-choice";
import { settingsActions, SETTINGS_OPEN_ID } from "../settings/settings-actions";
import { SettingsMain } from "../settings/settings-screen";
import { createSettings } from "../settings/settings-state";
import { createSetupCheck } from "../setup/setup-state";
import { GanttMain } from "../timeline/gantt-main";
import { GanttSidebar } from "../timeline/gantt-sidebar";
import { SIDEBAR_HIDDEN_BELOW } from "../timeline/sizes";
import { timelineActions } from "../timeline/timeline-actions";
import { createTimeline } from "../timeline/timeline-state";
import { IssueDetails } from "./details";
import { issueActions, type IssueControls } from "./issue-actions";
import { relationsActions, type RelationsControls } from "./relations-actions";
import { IssuesMain } from "./issues-main";
import { createIssues, type SessionLike } from "./issues-state";
import { IssuesSidebar } from "./sidebar";

/** The views of the rail. `Cmd+1` and `Cmd+4` (and `g i`, `g t`) switch to them. */
const VIEWS: readonly RailView[] = [
  { id: "issues", label: "Issues", icon: "list-checks", actionId: "view.issues" },
  { id: "gantt", label: "Gantt", icon: "chart-gantt", actionId: "view.gantt" },
];
const VIEW_IDS = VIEWS.map((view) => view.id);
/** Settings is at the bottom of the rail. It is not a saved view: the view behind it stays as it was. */
const FOOTER: readonly RailView[] = [{ id: "settings", label: "Settings", icon: "list-filter", actionId: SETTINGS_OPEN_ID }];

/** The whole window. `open` makes the window's session (`Library.open()` in the app). `check` is
 * `Setup.check()`. The rest is for the start code (`src/start/start-app.tsx`); a test app leaves it out:
 * `onSetupAgain` adds the "Set up again" action and buttons, and `takeOver` is asked once when the setup screen would show: if it
 * returns true, onboarding takes the window over and the setup check does not run. */
export function IssuesApp(props: {
  open: () => Promise<SessionLike>;
  check: () => Promise<Report>;
  onSetupAgain?: () => void;
  takeOver?: () => boolean;
  /** Settings removed the connection: the app shows onboarding. */
  onDisconnected?: () => void;
}) {
  const view = signal<"issues" | "gantt">("issues");
  const gantt = () => view() === "gantt";
  const setup = createSetupCheck(props.check, { auto: false });
  const issues = createIssues({ open: props.open, active: () => view() === "issues" });
  const timeline = createTimeline({ issues, active: gantt });
  // Settings (story 6.3): a view over the current one. It uses the window's session, starts nothing by itself,
  // and asks before it is left with changes that are not saved.
  const settings = createSettings({ session: issues.session, openLink: openUrl, onDisconnected: () => props.onDisconnected?.() });
  // The check starts when the setup screen shows (no saved issues, and a setup problem). With saved
  // issues the banner shows the same problem, and its button starts the check.
  const showsSetup = computed(() => issues.mode() === "setup" && view() === "issues");
  // With nothing saved and a setup problem, only the Issues view has the setup screen (and the way to onboarding). The app
  // may have opened on the timeline, which has nothing to show then. This is not saved as the last view.
  effect(() => {
    if (issues.mode() === "setup" && gantt()) view.set("issues");
  });
  let askedTakeOver = false;
  effect(() => {
    if (!showsSetup()) return;
    untracked(() => {
      if (!askedTakeOver) {
        askedTakeOver = true;
        if (props.takeOver?.() === true) return;
      }
      setup.controls.start();
    });
  });

  // The view that was used last. A person's own switch before the saved one is read wins.
  let switched = false;
  void loadLastView(VIEW_IDS).then((saved) => {
    if (saved === "gantt" && !switched) showGantt(false);
  });

  /** Goes to the timeline. The selected issue stays selected if the timeline has it. */
  function showGantt(save = true) {
    if (settings.open()) return settings.leave(() => showGantt(save));
    switched = true;
    const id = untracked(issues.selectedId);
    timeline.controls.activate();
    if (id !== null && !timeline.selectIfShown(id)) timeline.preselect(id);
    view.set("gantt");
    if (save) saveLastView("gantt");
    timeline.controls.showMain();
  }
  /** Goes to the Issues list. The selected issue stays selected if the list has it. */
  function showIssues() {
    if (settings.open()) return settings.leave(showIssues);
    switched = true;
    const id = untracked(timeline.selectedId);
    view.set("issues");
    saveLastView("issues");
    if (id !== null) issues.selectIfShown(id);
    issues.controls.showList();
  }

  /** The find window (stories 6.1 and 6.2). Opening a saved result shows it in the tree: in the timeline if its row
   * shows there, else in the Issues list. A late answer changes nothing once the person did something else. */
  let opening = 0;
  async function openFound(id: string, key: string) {
    const mine = ++opening;
    const fromGantt = gantt();
    if (fromGantt && timeline.selectIfShown(id)) {
      timeline.controls.openDetails(); // one step of the timeline's history
      return;
    }
    await issues.showFound(id, key, {
      wanted: () => mine === opening && gantt() === fromGantt,
      enter: () => {
        if (gantt()) showIssues();
      },
    });
  }
  const find = createFind({
    session: issues.session,
    openSaved: (id, key) => void openFound(id, key),
    openInJira: (key) => void issues.act.openKey(key),
    copyKey: (key) => void issues.act.copyText(key),
  });
  cleanup(issues.onChange(() => find.changed()));

  /** What the actions do: the view that shows decides. Both views share the session, so Sync is one. */
  const pick = <T,>(onIssues: () => T, onGantt: () => T): T => (gantt() ? onGantt() : onIssues());
  const controls: IssueControls = {
    move: (step) => pick(() => issues.controls.move(step), () => timeline.controls.move(step)),
    toggle: () => pick(issues.controls.toggle, timeline.controls.toggle),
    right: () => pick(issues.controls.right, timeline.controls.right),
    left: () => pick(issues.controls.left, timeline.controls.left),
    openAll: () => pick(issues.controls.openAll, timeline.controls.openAll),
    closeAll: () => pick(issues.controls.closeAll, timeline.controls.closeAll),
    setLayout: issues.controls.setLayout,
    toggleLayout: issues.controls.toggleLayout,
    goTo: (next) => {
      if (gantt()) showIssues();
      issues.controls.goTo(next);
    },
    showList: showIssues,
    showGantt: () => showGantt(),
    reload: () => pick(issues.controls.reload, timeline.controls.reload),
    sortBy: issues.controls.sortBy,
    reverseSort: issues.controls.reverseSort,
    openFilter: () => pick(issues.controls.openFilter, timeline.controls.openFilter),
    clearFilters: () => pick(issues.controls.clearFilters, timeline.controls.clearFilters),
    hasFilters: () => pick(issues.hasFilters, timeline.hasFilters),
    // Cmd+R: one sync (the window's), and the refresh of the issue that the view shows acts on.
    syncNow: () => void issues.controls.syncNow(gantt() ? timeline.refreshTarget : undefined),
    openInJira: () => void pick(() => issues.controls.openInJira(), () => timeline.controls.openInJira()),
    copyKey: () => void pick(() => issues.controls.copyKey(), () => timeline.controls.copyKey()),
    hasIssue: () => pick(issues.hasIssue, timeline.hasIssue),
    hasTarget: () => pick(issues.hasTarget, timeline.hasTarget),
    canToggle: () => pick(issues.canToggle, timeline.canToggle),
    canSync: issues.canSync,
    openDetails: () => pick(issues.controls.openDetails, timeline.controls.openDetails),
    closeDetails: () => pick(issues.controls.closeDetails, timeline.controls.closeDetails),
    canRefresh: () => pick(issues.canRefresh, timeline.canRefresh),
  };
  /** The relationships and back and forward: listed once, run on the view that shows. In the timeline they work only while its pane is open. */
  const shownOf = () => (gantt() ? timeline.shown : issues.shown);
  const paneOpen = () => !gantt() || timeline.detailsOpen();
  const relations: RelationsControls = {
    focusRelations: () => shownOf().focusRelations(),
    canFocusRelations: () => paneOpen() && shownOf().canFocusRelations(),
    moveActive: (step) => shownOf().moveActive(step),
    openActive: () => shownOf().openActive(),
    canOpenActive: () => paneOpen() && shownOf().canOpenActive(),
    leave: () => shownOf().leave(),
    back: () => void shownOf().back(),
    forward: () => void shownOf().forward(),
    canBack: () => paneOpen() && shownOf().canBack(),
    canForward: () => paneOpen() && shownOf().canForward(),
    openParent: () => shownOf().openParent(),
    canOpenParent: () => paneOpen() && shownOf().canOpenParent(),
    openFirstChild: () => shownOf().openFirstChild(),
    canOpenFirstChild: () => paneOpen() && shownOf().canOpenFirstChild(),
    openFirstBlocker: () => shownOf().openFirstBlocker(),
    canOpenFirstBlocker: () => paneOpen() && shownOf().canOpenFirstBlocker(),
  };
  const actions = [
    ...issueActions(controls),
    ...relationsActions(relations),
    ...timelineActions({ ...timeline.controls, hasIssue: timeline.hasIssue }),
    ...settingsActions(settings, { leaveTo: () => {} }),
  ];
  return (
    <AppLayout
      views={VIEWS}
      footerViews={FOOTER}
      currentView={() => (settings.open() ? "settings" : view())}
      // While the details open over the dates have their relationships focused, the main area's context is `relations`.
      mainContext={() => (settings.open() ? "settings" : gantt() ? (timeline.overlayRelations() ? "relations" : "timeline") : "list")}
      detailsContext={() => (shownOf().focused() ? "relations" : "details")}
      onContext={(context) => {
        issues.focus.context = context;
        timeline.focus.context = context;
      }}
      actions={actions}
      find={findHost(find)}
      layer={() => (gantt() ? timeline.filter.layer() : issues.filter.layer())}
      setup={{ ...setup.controls, again: props.onSetupAgain }}
      detailsShown={() => !settings.open() && (!gantt() || timeline.detailsPane())}
      sidebarHiddenAtStart={(name, width) => name === "settings" || (name === "gantt" && width < SIDEBAR_HIDDEN_BELOW)}
      sidebarOf={(shortcuts) => (
        <>
          <If when={!gantt() && !settings.open()}>
            <IssuesSidebar issues={issues} shortcuts={shortcuts} />
          </If>
          <If when={gantt() && !settings.open()}>
            <GanttSidebar timeline={timeline} issues={issues} shortcuts={shortcuts} />
          </If>
        </>
      )}
      main={(shortcuts, focusMain, layout) => {
        issues.focus.main = focusMain;
        timeline.focus.main = focusMain;
        return (
          <>
            <If when={!gantt() && !settings.open()}>
              <IssuesMain issues={issues} shortcuts={shortcuts} setup={setup} again={props.onSetupAgain !== undefined} />
            </If>
            <If when={gantt() && !settings.open()}>
              <GanttMain timeline={timeline} issues={issues} shortcuts={shortcuts} layout={layout} />
            </If>
            <If when={settings.open()}>
              <SettingsMain settings={settings} shortcuts={shortcuts} />
            </If>
          </>
        );
      }}
      detailsOf={(shortcuts) => (
        <>
          <If when={!gantt()}>
            <IssueDetails issues={issues} shortcuts={shortcuts} />
          </If>
          <If when={timeline.detailsPane()}>
            <IssueDetails issues={timeline} shortcuts={shortcuts} />
          </If>
        </>
      )}
    />
  );
}
