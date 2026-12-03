// The layout's state and its actions: which pane has the focus, the sidebar choice, and the widths
// of the sidebar and the details pane. The layout stays in TSX: Rust owns no layout state.

import { computed, effect, signal, Storage, untracked } from "nsh";
import type { ViewRef } from "nsh/types";

import type { Context } from "../shortcuts/action";
import { controlFocused } from "../shortcuts/focus";
import type { LayoutControls } from "./layout-actions";
import { cyclePane, type FocusPlace, type PaneId } from "./panes";
import { createSidebarChoice } from "./sidebar-choice";
import { DETAILS, fitWidths, limitWidth, parseSidebarWidth, RESIZE_STEP, SIDEBAR } from "./sizes";

/** The saved width of the sidebar, one for every view. */
export const SIDEBAR_WIDTH_KEY = "layout.sidebarWidth";

/** What the layout screen needs. */
export type Layout = ReturnType<typeof createLayout>;

/** Makes the layout state. `viewKey` is the current view's key (`none` until a view exists).
 * `knownViews` are the keys of every view, with `none`: their saved sidebar choices load at start.
 * `mainContext` is the action context of the main area: its view's. `detailsContext` is the context while the
 * details pane has the focus (`details`, or `relations` while its relationships have it). Call it in a component. */
export function createLayout(options: {
  viewKey: () => string;
  knownViews: readonly string[];
  mainContext: () => Context;
  detailsContext?: () => Context;
  /** Whether the details pane shows. Default: it always shows. The timeline starts with it closed. */
  detailsShown?: () => boolean;
  /** Whether a view starts with its sidebar hidden, given the width of the panes together (a person's choice wins). */
  sidebarHiddenAtStart?: (view: string, groupWidth: number) => boolean;
  /** How the saved sidebar choices are read (default: NSH `Storage`). Only a test gives it. */
  readItem?: (key: string) => Promise<string | null>;
}) {
  const focused = signal<FocusPlace>("main");
  const refs: Partial<Record<PaneId, ViewRef>> = {};
  const groupWidth = signal(0);
  // The default is decided once, when the panes first have a width: a window that grows later keeps it.
  let startWidth = 0;
  const sidebar = createSidebarChoice(options.viewKey, options.knownViews, (view) => {
    const width = groupWidth(); // read here, so that the choice is made again when the first width comes
    if (startWidth === 0) startWidth = width;
    return options.sidebarHiddenAtStart?.(view, startWidth) ?? false;
  }, options.readItem);
  /** The person's choice to show or hide the details pane, for each view (`details.<view>`). */
  const detailsChoice = createSidebarChoice(options.viewKey, options.knownViews, () => false, options.readItem, "details.");
  const detailsShown = () => (options.detailsShown?.() ?? true) && detailsChoice.shown();
  // The widths the person chose. They are kept, and what shows is `fitted`.
  const wantedSidebar = signal(SIDEBAR.initial);
  // The saved width comes with the saved sidebar choice. A drag, a step or a reset before it arrives wins.
  let widthTouched = false;
  void Promise.resolve()
    .then(() => (options.readItem ?? ((key: string) => Storage.getItem(key)))(SIDEBAR_WIDTH_KEY))
    .then((value) => {
      const width = parseSidebarWidth(value);
      if (width !== null && !widthTouched) wantedSidebar.set(width);
    })
    .catch(() => {}); // a failed read leaves the first width
  /** The person chose this sidebar width (a drag, a step or a reset): it is kept for the next start. */
  const chooseSidebar = (width: number) => {
    widthTouched = true;
    wantedSidebar.set(width);
    Storage.setItem(SIDEBAR_WIDTH_KEY, String(Math.round(width))).catch((error: unknown) => {
      console.error(`proji: could not save the sidebar width, so it will not survive a restart: ${error}`);
    });
  };
  const wantedDetails = signal(DETAILS.initial);
  /** The widths that show: the chosen ones, kept inside the window (see `fitWidths`). Computed, so
   * a smaller window, a shown sidebar or a new width cannot leave the main area too narrow. */
  const fitted = computed(() => fitWidths(groupWidth(), { sidebar: wantedSidebar(), details: wantedDetails() }, sidebar.shown()));
  const sidebarWidth = computed(() => fitted().sidebar || wantedSidebar());
  const detailsWidth = computed(() => fitted().details);
  /** The most each side pane may have now, for a drag: the main area keeps its minimum. */
  // Asked for the whole width: what is left after the main area's minimum and the other pane. Before the
  // first layout there is no width, and the pane's own width is the most.
  const sidebarMax = computed(() => limitWidth(SIDEBAR, groupWidth() || sidebarWidth(), groupWidth(), fitted().details));
  const detailsMax = computed(() => limitWidth(DETAILS, groupWidth() || detailsWidth(), groupWidth(), fitted().sidebar));

  /** The panes that show, in F6 order. The details pane shows unless the view or the person hid it. */
  const visiblePanes = computed<PaneId[]>(() => {
    const panes: PaneId[] = ["main"];
    if (sidebar.shown()) panes.unshift("sidebar");
    if (detailsShown()) panes.push("details");
    return panes;
  });

  /** The action context: the focused pane's. The sidebar has none of its own. */
  const context = computed<Context>(() => {
    const at = focused();
    return at === "main" ? options.mainContext() : at === "details" ? (options.detailsContext?.() ?? "details") : "global";
  });

  /** Moves the focus to a pane. Only `onFocusIn` sets `focused`, so it always tells where the focus
   * really is. If the focus does not move, nothing changes. */
  function focusPane(pane: PaneId) {
    refs[pane]?.focus();
  }

  /** The sidebar hid while it had the focus: the focus goes to the main area. Only a person's
   * toggle or view switch calls this, never a late read of the saved choice. */
  function leaveHiddenSidebar() {
    if (untracked(focused) === "sidebar" && !untracked(sidebar.shown)) focusPane("main");
    if (untracked(focused) === "details" && !untracked(detailsShown)) focusPane("main");
  }

  // Switching views can hide the sidebar (each view has its own choice).
  let lastView = untracked(options.viewKey);
  effect(() => {
    const view = options.viewKey();
    if (view === lastView) return;
    lastView = view;
    untracked(leaveHiddenSidebar);
  });

  /** The pane that "wider" and "narrower" resize, if the focus is in one. */
  const resizable = (): "sidebar" | "details" | null => {
    const at = focused();
    return at === "sidebar" || at === "details" ? at : null;
  };

  /** Widens (1) or narrows (-1) the focused pane by one step, from the width that shows, inside the
   * limits of a drag. */
  const resize = (direction: 1 | -1) => {
    const pane = resizable();
    if (pane === null) return;
    const group = groupWidth();
    const { sidebar: s, details: d } = fitted();
    if (pane === "sidebar") {
      chooseSidebar(limitWidth(SIDEBAR, s + direction * RESIZE_STEP, group, d));
    } else {
      wantedDetails.set(limitWidth(DETAILS, d + direction * RESIZE_STEP, group, s));
    }
  };

  const controls: LayoutControls = {
    toggleSidebar() {
      sidebar.toggle();
      leaveHiddenSidebar();
    },
    toggleDetails() {
      detailsChoice.toggle();
      leaveHiddenSidebar();
    },
    movePane: (step) => focusPane(cyclePane(untracked(visiblePanes), untracked(focused), step)),
    canResize: () => resizable() !== null,
    resize,
    resetSidebar: () => chooseSidebar(SIDEBAR.initial),
  };

  return {
    controls,
    context,
    focused: focused as () => FocusPlace,
    sidebarShown: sidebar.shown,
    detailsShown,
    /** The panes together have this width (0 until laid out). */
    groupWidth: groupWidth as () => number,
    sidebarWidth,
    detailsWidth,
    sidebarMax,
    detailsMax,
    /** Moves the keyboard focus to the main area. */
    focusMain: () => focusPane("main"),
    /** Shows the details pane if the person hid it (opening an issue's details does this). */
    showDetails(): boolean {
      if (untracked(detailsChoice.shown)) return false;
      detailsChoice.toggle();
      return true;
    },
    /** A pane takes its view, so that F6 can focus it. */
    setRef(pane: PaneId, ref: ViewRef) {
      refs[pane] = ref;
    },
    /** The focus came into a pane. */
    paneFocused(pane: PaneId) {
      controlFocused(); // two panes can share a context, so a context change alone is not enough
      focused.set(pane);
    },
    /** The focus came into the rail, the title bar or the hint bar. */
    otherFocused() {
      controlFocused();
      focused.set("other");
    },
    /** The panes together have this width now. */
    setGroupWidth: (width: number) => groupWidth.set(width),
    /** A drag gave the sidebar this width: the person chose it. */
    setSidebarWidth: chooseSidebar,
    /** A drag gave the details pane this width: the person chose it. */
    setDetailsWidth: (width: number) => wantedDetails.set(width),
  };
}
