// The app's views in their window: one `Session` for the window, the layout, the actions, and the setup
// check. `App.tsx` and the test app both use it: they differ only in how the session opens.
//
// Five views, the Issues list, Planning, Sprint, the project timeline (Gantt) and the relation map. The session and the sync belong to the window:
// `createIssues` opens the session and starts the sync schedule ONCE, and the other views' states use that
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

import { cleanup, computed, effect, openUrl, signal, untracked, UrlScheme } from "nsh";
import { Application, Window } from "nsh/desktop";
import type { Report } from "jira";

import { changeActions } from "../changes/changes-actions";
import { ChangesHost } from "../changes/changes-host";
import { createQuit } from "../changes/quit-state";
import type { GuardClose } from "../start/close-guard";
import { createChanges } from "../changes/changes-state";
import { findHost } from "../find/find-host";
import { createFind } from "../find/find-state";
import { AppLayout } from "../layout/app-layout";
import type { RailView } from "../layout/rail";
import { loadLastView, saveLastView } from "../layout/view-choice";
import { settingsActions, SETTINGS_OPEN_ID } from "../settings/settings-actions";
import { SettingsMain } from "../settings/settings-screen";
import { createSettings } from "../settings/settings-state";
import { createSetupCheck } from "../setup/setup-state";
import { boardActions, columnActions, moveActions, type BoardControls } from "../boards/board-actions";
import { createBoardChoice } from "../boards/board-state";
import { ToastLayer } from "../toasts/toast-stack";
import { createPlanning } from "../boards/planning-state";
import { PlanningMain } from "../boards/planning-main";
import { PlanningSidebar } from "../boards/planning-sidebar";
import { createSprint } from "../boards/sprint-state";
import { SprintMain } from "../boards/sprint-main";
import { SprintSidebar } from "../boards/sprint-sidebar";
import { mapActions } from "../map/map-actions";
import { MapMain } from "../map/map-main";
import { MapSidebar } from "../map/map-sidebar";
import { createMap } from "../map/map-state";
import { GanttMain } from "../timeline/gantt-main";
import { GanttSidebar } from "../timeline/gantt-sidebar";
import { SIDEBAR_HIDDEN_BELOW } from "../timeline/sizes";
import { timelineActions } from "../timeline/timeline-actions";
import { createTimeline } from "../timeline/timeline-state";
import { IssueDetails } from "./details";
import { issueActions, type IssueControls } from "./issue-actions";
import { issueKeyOfLink } from "./issue-link";
import { relationsActions, type RelationsControls } from "./relations-actions";
import { IssuesMain } from "./issues-main";
import { createIssues, type SessionLike } from "./issues-state";
import { menuNumberActions } from "../ui/menu-numbers";
import { createRequestUse } from "../usage/request-use";
import { IssuesSidebar } from "./sidebar";

/** The views of the rail, in the order of docs/views.md. `Cmd+1` to `Cmd+5` (and `g i`, `g p`, `g s`, `g t`, `g m`) switch to them. */
type ViewId = "issues" | "planning" | "sprint" | "gantt" | "map";
const VIEWS: readonly RailView[] = [
  { id: "issues", label: "Issues", icon: "list-checks", actionId: "view.issues" },
  { id: "planning", label: "Planning", icon: "calendar-range", actionId: "view.planning" },
  { id: "sprint", label: "Sprint", icon: "kanban", actionId: "view.sprint" },
  { id: "gantt", label: "Gantt", icon: "chart-gantt", actionId: "view.gantt" },
  { id: "map", label: "Map", icon: "network", actionId: "view.map" },
];
const VIEW_IDS = VIEWS.map((view) => view.id);

/** Shares of NSH's 200 ms for all quit listeners together. The draft gets most of it: closing only stops a sync, and a sync that stops saves nothing. */
const QUIT_SAVE_MS = 150;
const QUIT_CLOSE_MS = 40;
/** Settings is at the bottom of the rail. It is not a saved view: the view behind it stays as it was. */
const FOOTER: readonly RailView[] = [{ id: "settings", label: "Settings", icon: "settings", actionId: SETTINGS_OPEN_ID }];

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
  /** The window asks before it closes (`src/start/app-window.tsx`). A test app without it has a window that closes by itself. */
  guardClose?: GuardClose;
}) {
  const view = signal<ViewId>("issues");
  const gantt = () => view() === "gantt";
  const onPlanning = () => view() === "planning";
  const onSprint = () => view() === "sprint";
  const onMap = () => view() === "map";
  const setup = createSetupCheck(props.check, { auto: false });
  const issues = createIssues({ open: props.open, active: () => view() === "issues" });
  const timeline = createTimeline({ issues, active: gantt });
  const map = createMap({ issues, active: onMap });
  // Settings (story 6.3): a view over the current one. It uses the window's session, starts nothing by itself,
  // and asks before it is left with changes that are not saved.
  // `changes` is made below: Settings calls this only after a person allowed or turned off changes.
  const settings = createSettings({ session: issues.session, openLink: openUrl, onDisconnected: () => props.onDisconnected?.(), onRealChanged: () => changes.refreshReal() });
  // Planning and Sprint share ONE board choice, and the window's one session (`issues.session`): a view switch opens nothing and starts no sync.
  const choice = createBoardChoice({ issues, active: () => onPlanning() || onSprint() });
  const planning = createPlanning({ issues, choice, active: onPlanning });
  const sprint = createSprint({ issues, choice, active: onSprint });
  // The check starts when the setup screen shows (no saved issues, and a setup problem). With saved
  // issues the banner shows the same problem, and its button starts the check.
  const showsSetup = computed(() => issues.mode() === "setup" && view() === "issues");
  // With nothing saved and a setup problem, only the Issues view has the setup screen (and the way to onboarding). The app
  // may have opened on the timeline, which has nothing to show then. This is not saved as the last view.
  effect(() => {
    if (issues.mode() === "setup" && view() !== "issues") view.set("issues");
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

  // The view that was used last. A person's own switch before the saved one is read wins, and so does opening Settings: a
  // saved view that is read late never opens over Settings, nor closes it.
  let switched = false;
  effect(() => {
    if (settings.open()) switched = true;
  });
  void loadLastView(VIEW_IDS).then((saved) => {
    if (switched || untracked(settings.open)) return;
    if (saved === "gantt") showGantt(false);
    else if (saved === "map") showMap(false);
    else if (saved === "planning" || saved === "sprint") showBoard(saved, false);
  });

  /** Goes to the timeline. The selected issue stays selected if the timeline has it. */
  function showGantt(save = true) {
    if (settings.open()) return settings.leave(() => showGantt(save));
    switched = true;
    const id = selectedNow();
    timeline.controls.activate();
    if (id !== null && !timeline.selectIfShown(id)) timeline.preselect(id);
    view.set("gantt");
    if (save) saveLastView("gantt");
    timeline.controls.showMain();
  }
  /** Goes to the relation map: it shows the connected group of the selected issue (story 10.1). */
  function showMap(save = true) {
    if (settings.open()) return settings.leave(() => showMap(save));
    switched = true;
    map.controls.activate(selectedNow());
    view.set("map");
    if (save) saveLastView("map");
    map.controls.showMain();
  }
  /** The issue that the view on screen has selected, or `null`. */
  const selectedNow = (): string | null => {
    const now = untracked(view);
    if (now === "gantt") return untracked(timeline.selectedId);
    if (now === "planning") return untracked(planning.selectedIssue);
    if (now === "sprint") return untracked(sprint.selectedIssue);
    if (now === "map") return untracked(map.selectedId);
    return untracked(issues.selectedIssue);
  };
  /** Goes to Planning or Sprint. The selected issue stays selected if the view shows it. It uses saved data and starts no sync. */
  function showBoard(next: "planning" | "sprint", save = true) {
    if (settings.open()) return settings.leave(() => showBoard(next, save));
    switched = true;
    const id = selectedNow();
    const target = next === "planning" ? planning : sprint;
    view.set(next);
    if (save) saveLastView(next);
    if (id !== null && !target.selectIfShown(id)) target.preselect(id);
    target.controls.showMain();
  }
  /** Goes to the Issues list. The selected issue stays selected if the list has it. */
  function showIssues() {
    if (settings.open()) return settings.leave(showIssues);
    switched = true;
    const id = selectedNow();
    view.set("issues");
    saveLastView("issues");
    if (id !== null) issues.selectIfShown(id);
    issues.controls.showList();
  }

  /** What the actions do: the view that shows decides. All the views share the session, so Sync is one. */
  const pick = <T,>(onIssues: () => T, onGantt: () => T, onPlanning_: () => T, onSprint_: () => T, onMap_: () => T): T => {
    const now = view();
    return now === "gantt" ? onGantt() : now === "planning" ? onPlanning_() : now === "sprint" ? onSprint_() : now === "map" ? onMap_() : onIssues();
  };
  const none = () => {};
  /** The project of the view on screen, for the title bar. Behind Settings, it is the project of the view it opened over. */
  const projectName = computed<string | null>(() => {
    const projects = issues.read()?.projects ?? [];
    const named = (id: string) => projects.find((item) => item.view === id)?.title ?? null;
    const ofBoard = () => choice.picker()?.projects.find((item) => item.key === choice.project())?.name ?? null;
    const ofIssues = () => {
      if (issues.view().startsWith("project:")) return named(issues.view());
      return projects.length > 1 ? "All projects" : (projects[0]?.title ?? null);
    };
    return pick(ofIssues, () => named(`project:${timeline.project()}`), ofBoard, ofBoard, () => named(`project:${map.read()?.project ?? ""}`));
  });
  /** The find window (stories 6.1 and 6.2). Opening a saved result shows it in the view that shows, if its row or card is
   * there now, else in the Issues list's tree. A late answer changes nothing once the person did something else. */
  let opening = 0;
  async function openFound(id: string, key: string) {
    // From Settings, a result leaves Settings first (it asks about changes that are not saved), then opens.
    if (settings.open()) return settings.leave(() => void openFound(id, key));
    const mine = ++opening;
    const from = untracked(view);
    const here = from === "gantt" ? timeline : from === "planning" ? planning : from === "sprint" ? sprint : from === "map" ? map : null;
    if (here !== null && here.selectIfShown(id)) {
      here.controls.openDetails(); // one step of that view's history
      return;
    }
    await issues.showFound(id, key, {
      wanted: () => mine === opening && view() === from,
      enter: () => {
        if (view() !== "issues") showIssues();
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
  // Links `proji://issue/<KEY>` (`issue-link.ts`), from a launcher or a script. The system brings the window forward (`reopen`).
  // A saved issue opens as a quick find result does. One that is not saved opens in Jira, as quick find opens it. A link that
  // came before the session opened waits for it; a newer link replaces it. A link that is not an issue link does nothing.
  const linked = signal<string | null>(null);
  cleanup(
    UrlScheme.on("open", ({ url }) => {
      const key = issueKeyOfLink(url);
      if (key !== null) linked.set(key);
    }),
  );
  effect(() => {
    const key = linked();
    const open = issues.session();
    if (key === null || open === null) return;
    untracked(() => {
      linked.set(null);
      void openLinked(open, key);
    });
  });
  async function openLinked(open: SessionLike, key: string) {
    let id: string | null = null;
    try {
      id = (await open.find({ text: key })).rows.find((row) => row.key.toUpperCase() === key)?.id ?? null;
    } catch {
      id = null; // the index could not be read: Jira still opens it
    }
    if (open !== untracked(issues.session)) return; // the window closed meanwhile
    if (id !== null) void openFound(id, key);
    else void issues.act.openKey(key);
  }
  // The change screens (stories 8.1 to 8.3). The target is the issue that "Open in Jira" acts on in the view that shows. ONE `onChanges` listener, here:
  // it reads every view again (the views show open changes already: Rust applies them) and the shown issue's changes and details.
  const views = [issues, timeline, planning, sprint, map] as const;
  const requestUse = createRequestUse(issues.session);
  const changes = createChanges({
    session: issues.session,
    target: () => pick(() => issues.target(), () => timeline.target(), () => planning.target(), () => sprint.target(), () => map.target()),
    changed: (revision) => {
      issues.notifyChanges({ revision });
      for (const one of views) {
        one.shown.reload();
        one.details.reread();
      }
    },
    openInJira: (key) => void issues.act.openKey(key),
    showIssue: (id, key) => void openFound(id, key),
    keyOf: async (id) => {
      try {
        return (await issues.session()?.readRelations(id))?.relations?.subject.openKey ?? null;
      } catch {
        return null;
      }
    },
    say: issues.say,
  });
  issues.setChanges(changes);
  // The details pane shows the changes of its issue: it follows the shown issue of the view on screen.
  effect(() => {
    const id = pick(() => issues.shown.id(), () => timeline.shown.id(), () => planning.shown.id(), () => sprint.shown.id(), () => map.shown.id());
    untracked(() => changes.watch(id));
  });
  // The draft is saved when the view changes, and when the window closes.
  effect(() => {
    view();
    settings.open();
    untracked(() => void changes.flush());
  });
  // ONE place saves the draft and then closes the session, in that order, with a time limit. NSH starts every quit
  // listener's work at the same moment (nsh-core 0.7.2 `Core::start_quit` spawns each future, then waits for all of
  // them), so a second listener that closes would race the flush instead of following it. The engine allows 200 ms for
  // all of them (`quit.rs` `QUIT_TIMEOUT`), so each step has its own limit and quitting never hangs. The window's
  // `cleanup` is not awaited by NSH and may not run on quit at all; `issues-state.ts` does the same order there.
  const within = (work: Promise<unknown>, limit: number) => Promise.race([work.catch(() => undefined), new Promise<void>((done) => setTimeout(done, limit))]);
  cleanup(
    Application.on("quit", async () => {
      await within(changes.flush(), QUIT_SAVE_MS);
      await within(issues.session()?.close() ?? Promise.resolve(), QUIT_CLOSE_MS);
    }),
  );
  // The Quit item and Cmd+Q only ask now: `quit-state.ts` always quits or shows its question. The listener goes with this window's
  // content, so with no window (or in onboarding) they quit as before.
  const showWindow = () => {
    const main = Window.get("main");
    main?.show(); // it also restores a minimized window
    main?.focus();
  };
  // The window gives its own way to close with each request.
  let closeWindow: () => void = () => {};
  const quit = createQuit({ session: issues.session, quit: () => Application.quit(), closeWindow: () => closeWindow(), keep: () => Application.cancelQuitRequest(), show: () => showWindow() });
  cleanup(Application.on("quitRequest", () => quit.requested()));
  const unguard = props.guardClose?.((close) => {
    closeWindow = close;
    quit.closeRequested();
  });
  if (unguard !== undefined) cleanup(unguard);
  /** The shown fields of the view on screen. The timeline has no choice. */
  const display = () => pick(() => issues.display, () => null, () => planning.display, () => sprint.display, () => null);
  const controls: IssueControls = {
    openDisplay: () => display()?.openMenu(),
    toggleField: (field) => display()?.toggle(field),
    canDisplay: () => display()?.ready() === true,
    move: (step) => pick(() => issues.controls.move(step), () => timeline.controls.move(step), () => planning.controls.move(step), () => sprint.controls.move(step), () => (step === 1 ? map.controls.next() : map.controls.previous())),
    toggle: () => pick(issues.controls.toggle, timeline.controls.toggle, planning.controls.toggle, none, none),
    right: () => pick(issues.controls.right, timeline.controls.right, planning.controls.right, sprint.controls.right, none),
    left: () => pick(issues.controls.left, timeline.controls.left, planning.controls.left, sprint.controls.left, none),
    openAll: () => pick(issues.controls.openAll, timeline.controls.openAll, planning.controls.openAll, none, none),
    closeAll: () => pick(issues.controls.closeAll, timeline.controls.closeAll, planning.controls.closeAll, none, none),
    setLayout: issues.controls.setLayout,
    toggleLayout: issues.controls.toggleLayout,
    setGroup: issues.controls.setGroup,
    goTo: (next) => {
      // From Settings, "My issues" and "All issues" leave Settings first (it asks about changes that are not saved).
      if (settings.open()) return settings.leave(() => controls.goTo(next));
      if (view() !== "issues") showIssues();
      issues.controls.goTo(next);
    },
    showList: showIssues,
    showGantt: () => showGantt(),
    reload: () => pick(issues.controls.reload, timeline.controls.reload, planning.controls.reload, sprint.controls.reload, map.controls.reload),
    sortBy: issues.controls.sortBy,
    reverseSort: issues.controls.reverseSort,
    openFilter: () => pick(issues.controls.openFilter, timeline.controls.openFilter, planning.controls.openFilter, sprint.controls.openFilter, map.controls.openFilter),
    clearFilters: () => pick(issues.controls.clearFilters, timeline.controls.clearFilters, planning.controls.clearFilters, sprint.controls.clearFilters, map.controls.clearFilters),
    hasFilters: () => pick(issues.hasFilters, timeline.hasFilters, planning.hasFilters, sprint.hasFilters, map.hasFilters),
    // Cmd+R: one sync (the window's), and the refresh of the issue that the view shows acts on.
    syncNow: () => void issues.controls.syncNow(pick(() => undefined, () => timeline.refreshTarget, () => planning.refreshTarget, () => sprint.refreshTarget, () => map.refreshTarget)),
    openInJira: () => void pick(() => issues.controls.openInJira(), () => timeline.controls.openInJira(), () => planning.controls.openInJira(), () => sprint.controls.openInJira(), () => map.controls.openInJira()),
    copyKey: () => void pick(() => issues.controls.copyKey(), () => timeline.controls.copyKey(), () => planning.controls.copyKey(), () => sprint.controls.copyKey(), () => map.controls.copyKey()),
    copyLink: () => void pick(() => issues.controls.copyLink(), () => timeline.controls.copyLink(), () => planning.controls.copyLink(), () => sprint.controls.copyLink(), () => map.controls.copyLink()),
    openPull: () => void pick(() => issues.controls.openPull(), () => timeline.controls.openPull(), () => planning.controls.openPull(), () => sprint.controls.openPull(), () => map.controls.openPull()),
    hasIssue: () => pick(issues.hasIssue, timeline.hasIssue, planning.hasIssue, sprint.hasIssue, map.hasIssue),
    hasTarget: () => pick(issues.hasTarget, timeline.hasTarget, planning.hasTarget, sprint.hasTarget, map.hasTarget),
    canToggle: () => pick(issues.canToggle, timeline.canToggle, planning.canToggle, sprint.canToggle, () => false),
    canSync: issues.canSync,
    openDetails: () => pick(issues.controls.openDetails, timeline.controls.openDetails, planning.controls.openDetails, sprint.controls.openDetails, map.controls.openDetails),
    closeDetails: () => pick(issues.controls.closeDetails, timeline.controls.closeDetails, planning.controls.closeDetails, sprint.controls.closeDetails, map.controls.closeDetails),
    canRefresh: () => pick(issues.canRefresh, timeline.canRefresh, planning.canRefresh, sprint.canRefresh, map.canRefresh),
  };
  /** The board choice and the two views' own actions. */
  const boards: BoardControls = {
    showPlanning: () => showBoard("planning"),
    showSprint: () => showBoard("sprint"),
    chooseBoard: choice.controls.openBoardMenu,
    chooseProject: choice.controls.openProjectMenu,
    refreshBoard: () => void choice.controls.refresh().then(() => onPlanning() && planning.controls.reread()),
    hasBoard: choice.canRefresh,
    hasProjects: () => (choice.picker()?.projects.length ?? 0) > 0,
    stepSprint(by) {
      const list = sprint.read()?.sprints ?? [];
      const at = list.findIndex((item) => item.current);
      const next = list[at + by];
      if (next !== undefined) sprint.controls.chooseSprint(next.id, next.active);
    },
    resetLaneWidth: () => sprint.controls.resetLaneWidth(),
    toggleByPerson: () => display()?.byPerson?.toggle(),
    canByPerson: () => display()?.byPerson !== undefined && display()?.ready() === true,
    toggleHide: (what) => display()?.hide?.toggle(what),
    canHide: () => display()?.hide !== undefined && display()?.ready() === true,
    canStepSprint(by) {
      const list = sprint.read()?.sprints ?? [];
      const at = list.findIndex((item) => item.current);
      return at >= 0 && list[at + by] !== undefined;
    },
  };
  /** The relationships and back and forward: listed once, run on the view that shows. In the timeline they work only while its pane is open. */
  const shownOf = () => pick(() => issues.shown, () => timeline.shown, () => planning.shown, () => sprint.shown, () => map.shown);
  const paneOpen = () => !settings.open() && (!gantt() || timeline.detailsOpen());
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
  const relationActions = relationsActions(relations);
  // Only the focused relationships' own actions (Enter, Esc) come first: the hint bar shows five, and "Open in Jira" must not push them out.
  const inRelations = (action: { contexts: readonly string[] }) => action.contexts.every((context) => context === "relations");
  const actions = [
    ...relationActions.filter(inRelations),
    ...issueActions(controls),
    ...boardActions(boards),
    ...menuNumberActions(),
    ...moveActions({
      toggleSelect: planning.toggleSelect,
      canToggleSelect: planning.canToggleSelect,
      openMoveTo: planning.controls.openMoveTo,
      canMoveTo: planning.canMoveTo,
      moveUp: planning.controls.moveUp,
      moveDown: planning.controls.moveDown,
      moveFirst: planning.controls.moveFirst,
      moveLast: planning.controls.moveLast,
      canMove: planning.canMove,
      canResultCheck: planning.canResultCheck,
      canResultClose: planning.canResultClose,
      canResultDismiss: planning.canResultDismiss,
      resultCheck: () => planning.controls.resultCheck(),
      resultClose: () => planning.controls.resultClose(),
      resultDismiss: () => planning.controls.resultDismiss(),
    }),
    ...columnActions({
      openColumn: sprint.controls.openColumn,
      canColumn: sprint.canColumn,
    }),
    ...relationActions.filter((action) => !inRelations(action)),
    ...timelineActions({ ...timeline.controls, hasIssue: timeline.hasIssue }),
    ...mapActions({ ...map.controls, hasIssue: map.hasIssue, hasLane: map.hasLane, showMap: () => showMap() }),
    ...settingsActions(settings, { leaveTo: () => {} }),
    ...changeActions({
      openStatus: () => changes.controls.open("status"),
      openAssignee: () => changes.controls.open("assignee"),
      openLabels: () => changes.controls.open("labels"),
      openParent: () => changes.controls.open("parent"),
      openComment: () => changes.controls.open("comment"),
      openList: () => changes.controls.open("list"),
      hasTarget: changes.hasTarget,
      commentOpen: () => changes.menu() === "comment",
      canPost: changes.comment.canPost,
      post: changes.comment.post,
      screenOpen: () => quit.question() !== null || changes.menu() !== null || changes.closing() !== null,
      escape: () => (quit.question() !== null ? quit.keepOpen() : changes.controls.escape()),
      check: () => changes.controls.check(),
      askClose: () => changes.controls.askClose(),
      dismiss: () => changes.controls.dismiss(),
      cancel: () => changes.controls.cancel(),
      canCancel: changes.canCancel,
      canCheck: changes.canCheck,
      canClose: changes.canClose,
      canDismiss: changes.canDismiss,
    }),
  ];
  return (
    <AppLayout
      views={VIEWS}
      footerViews={FOOTER}
      currentView={() => (settings.open() ? "settings" : view())}
      // While the details open over the dates have their relationships focused, the main area's context is `relations`.
      mainContext={() => (settings.open() ? "settings" : gantt() ? (timeline.overlayRelations() ? "relations" : "timeline") : onMap() ? "map" : onPlanning() ? "planning" : onSprint() ? "sprint" : "list")}
      detailsContext={() => (shownOf().focused() ? "relations" : "details")}
      onLayer={(layer) => {
        sprint.focus.layer = layer;
      }}
      onContext={(context) => {
        issues.focus.context = context;
        timeline.focus.context = context;
        planning.focus.context = context;
        sprint.focus.context = context;
        map.focus.context = context;
      }}
      projectName={projectName}
      accountName={() => issues.status()?.accountName ?? null}
      realBadge={() => changes.real()?.badge ?? null}
      requestUse={requestUse}
      actions={actions}
      topLayer={quit.layer}
      layer={() => changes.layer() ?? pick(() => issues.display.layer() ?? issues.filter.layer(), () => timeline.filter.layer(), () => planning.filter.layer(), () => sprint.filter.layer(), () => map.filter.layer())}
      overlay={(shortcuts) => <ChangesHost changes={changes} quit={quit} shortcuts={shortcuts} />}
      find={findHost(find)}
      setup={{ ...setup.controls, again: props.onSetupAgain }}
      detailsShown={() => !settings.open() && (!gantt() || timeline.detailsPane())}
      sidebarHiddenAtStart={(name, width) => name === "settings" || (name === "gantt" && width < SIDEBAR_HIDDEN_BELOW)}
      sidebarOf={(shortcuts) => (
        <>
          <If when={view() === "issues" && !settings.open()}>
            <IssuesSidebar issues={issues} shortcuts={shortcuts} />
          </If>
          <If when={onPlanning() && !settings.open()}>
            <PlanningSidebar planning={planning} issues={issues} shortcuts={shortcuts} />
          </If>
          <If when={onSprint() && !settings.open()}>
            <SprintSidebar sprint={sprint} issues={issues} shortcuts={shortcuts} />
          </If>
          <If when={gantt() && !settings.open()}>
            <GanttSidebar timeline={timeline} issues={issues} shortcuts={shortcuts} />
          </If>
          <If when={onMap() && !settings.open()}>
            <MapSidebar map={map} issues={issues} shortcuts={shortcuts} />
          </If>
        </>
      )}
      main={(shortcuts, focusMain, layout) => {
        issues.focus.main = focusMain;
        timeline.focus.main = focusMain;
        planning.focus.main = focusMain;
        sprint.focus.main = focusMain;
        map.focus.main = focusMain;
        choice.focus.main = focusMain;
        return (
          <>
            <If when={view() === "issues" && !settings.open()}>
              <IssuesMain issues={issues} shortcuts={shortcuts} setup={setup} again={props.onSetupAgain !== undefined} />
            </If>
            <If when={onPlanning() && !settings.open()}>
              <PlanningMain planning={planning} issues={issues} shortcuts={shortcuts} />
            </If>
            <If when={onSprint() && !settings.open()}>
              <SprintMain sprint={sprint} issues={issues} shortcuts={shortcuts} />
            </If>
            <If when={gantt() && !settings.open()}>
              <GanttMain timeline={timeline} issues={issues} shortcuts={shortcuts} layout={layout} />
            </If>
            <If when={onMap() && !settings.open()}>
              <MapMain map={map} issues={issues} shortcuts={shortcuts} />
            </If>
            <If when={settings.open()}>
              <SettingsMain settings={settings} shortcuts={shortcuts} />
            </If>
            <ToastLayer toasts={issues.toasts} />
          </>
        );
      }}
      detailsOf={(shortcuts, _focusMain, layout) => (
        <>
          <If when={view() === "issues" && !settings.open()}>
            <IssueDetails issues={issues} shortcuts={shortcuts} showPane={layout.showDetails} />
          </If>
          <If when={onPlanning() && !settings.open()}>
            <IssueDetails issues={planning} shortcuts={shortcuts} showPane={layout.showDetails} />
          </If>
          <If when={onSprint() && !settings.open()}>
            <IssueDetails issues={sprint} shortcuts={shortcuts} showPane={layout.showDetails} />
          </If>
          <If when={onMap() && !settings.open()}>
            <IssueDetails issues={map} shortcuts={shortcuts} showPane={layout.showDetails} />
          </If>
          <If when={timeline.detailsPane()}>
            <IssueDetails issues={timeline} shortcuts={shortcuts} showPane={layout.showDetails} />
          </If>
        </>
      )}
    />
  );
}
