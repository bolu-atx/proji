// The "Display" menu of one view (story 7.4): which fields show, and whether the menu is open. Each
// view owns one, like its filter state. The view keeps the choices (for each Issues view or board).

import { computed, signal, untracked } from "nsh";

import type { Layer } from "../shortcuts/action";
import type { Field, Shown } from "./fields";

/** The actions that run while the menu is open: the menu's rows run them through the one action list. */
const MENU_ACTIONS = ["list.show.assignee", "list.show.due", "list.show.labels", "list.show.pulls", "board.byPerson", "plan.hideIssues", "plan.hideEpics"] as const;

export function createDisplay(options: {
  /** The fields that show now. */
  shown: () => Shown;
  /** Keeps a new choice. */
  keep: (next: Shown) => void;
  /** True if there is a view or a board to choose fields for. */
  ready: () => boolean;
  /** Only Planning and Sprint have it (stories 7.6 and 7.7): whether it is grouped by person, and a change of that. */
  byPerson?: { on: () => boolean; toggle: () => void };
  /** Only Planning has it (story 7.8): the completed work that it hides, and a change of that. */
  hide?: { on: (what: "issues" | "epics") => boolean; toggle: (what: "issues" | "epics") => void };
  /** Moves the keyboard focus back to the list. */
  focusList: () => void;
}) {
  const open = signal(false);
  /** How the menu was opened: by a key or the palette (the focus goes back to the list) or by its button (NSH puts it back on the button). */
  let openedBy: "action" | "button" = "button";

  function setOpen(next: boolean) {
    if (next === untracked(open)) return;
    if (next) openedBy = "button";
    open.set(next);
    if (!next && openedBy === "action") options.focusList();
  }

  const layer = computed<Layer | null>(() => (open() ? { id: "list-menu", allow: MENU_ACTIONS } : null));

  return {
    shown: options.shown,
    ready: options.ready,
    byPerson: options.byPerson,
    hide: options.hide,
    open: open as () => boolean,
    setOpen,
    layer,
    /** Opens the menu from an action. */
    openMenu() {
      if (!untracked(options.ready)) return;
      openedBy = "action";
      open.set(true);
    },
    /** Shows the field if it is hidden, hides it if it shows. */
    toggle(field: Field) {
      if (!untracked(options.ready)) return;
      const now = untracked(options.shown);
      options.keep({ ...now, [field]: !now[field] });
    },
  };
}

export type Display = ReturnType<typeof createDisplay>;
