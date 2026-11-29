// The layout's state and its actions: which pane has the focus, the sidebar choice, and the widths
// of the sidebar and the details pane. The layout stays in TSX: Rust owns no layout state.

import { computed, effect, signal, untracked } from "nsh";
import type { ViewRef } from "nsh/types";

import type { Context } from "../shortcuts/action";
import { controlFocused } from "../shortcuts/focus";
import type { LayoutControls } from "./layout-actions";
import { cyclePane, type FocusPlace, type PaneId } from "./panes";
import { createSidebarChoice } from "./sidebar-choice";
import { DETAILS, limitWidth, RESIZE_STEP, SIDEBAR } from "./sizes";

/** What the layout screen needs. */
export type Layout = ReturnType<typeof createLayout>;

/** Makes the layout state. `viewKey` is the current view's key (`none` until a view exists).
 * `mainContext` is the action context of the main area: its view's. Call it in a component. */
export function createLayout(options: { viewKey: () => string; mainContext: () => Context }) {
  const focused = signal<FocusPlace>("main");
  const refs: Partial<Record<PaneId, ViewRef>> = {};
  const sidebar = createSidebarChoice(options.viewKey);
  const sidebarWidth = signal(SIDEBAR.initial);
  const detailsWidth = signal(DETAILS.initial);
  const groupWidth = signal(0);

  /** The panes that show, in F6 order. The details pane always shows. */
  const visiblePanes = computed<PaneId[]>(() => (sidebar.hidden() ? ["main", "details"] : ["sidebar", "main", "details"]));

  /** The action context: the focused pane's. The sidebar has none of its own. */
  const context = computed<Context>(() => {
    const at = focused();
    return at === "main" ? options.mainContext() : at === "details" ? "details" : "global";
  });

  /** Moves the focus to a pane. The context follows at once, then `onFocusIn` confirms it. */
  function focusPane(pane: PaneId) {
    focused.set(pane);
    refs[pane]?.focus();
  }

  // A pane that hides gives up the focus to the main area.
  effect(() => {
    if (focused() === "sidebar" && sidebar.hidden()) untracked(() => focusPane("main"));
  });

  /** The pane that "wider" and "narrower" resize, if the focus is in one. */
  const resizable = (): "sidebar" | "details" | null => {
    const at = focused();
    return at === "sidebar" || at === "details" ? at : null;
  };

  /** Widens (1) or narrows (-1) the focused pane by one step, inside its limits. */
  const resize = (direction: 1 | -1) => {
    const pane = resizable();
    if (pane === null) return;
    const group = groupWidth();
    const sidebarShown = sidebar.hidden() ? 0 : sidebarWidth();
    if (pane === "sidebar") {
      sidebarWidth.set(limitWidth(SIDEBAR, sidebarWidth() + direction * RESIZE_STEP, group, detailsWidth()));
    } else {
      detailsWidth.set(limitWidth(DETAILS, detailsWidth() + direction * RESIZE_STEP, group, sidebarShown));
    }
  };

  const controls: LayoutControls = {
    toggleSidebar: sidebar.toggle,
    movePane: (step) => focusPane(cyclePane(untracked(visiblePanes), untracked(focused), step)),
    canResize: () => resizable() !== null,
    resize,
  };

  return {
    controls,
    context,
    focused: focused as () => FocusPlace,
    sidebarHidden: sidebar.hidden,
    sidebarWidth: sidebarWidth as () => number,
    detailsWidth: detailsWidth as () => number,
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
    /** A drag gave the sidebar this width. */
    setSidebarWidth: (width: number) => sidebarWidth.set(width),
    /** A drag gave the details pane this width. */
    setDetailsWidth: (width: number) => detailsWidth.set(width),
  };
}
