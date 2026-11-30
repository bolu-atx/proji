// The sort and the filters of the list (story 4.3): what a person chose, for each view. Rust owns
// every rule (the order, what matches, the choices, the words). This file keeps the choices, saves
// them (`choices.ts`), and asks for a new read when one changes.
//
// - Both layouts of a view share its sort and filters.
// - The rows that a person closes while a filter is on are in `filterClosed`: memory only, never
//   saved. Rust uses that list, and not the saved closed rows, while a filter is on. It is emptied
//   whenever the filters change or the person leaves the view, so closing a row during a filter lasts
//   only until the filter changes, and clearing the filter brings back the saved closed rows as
//   they were.
// - The open menus are signals here, so that the shortcut layer can block the app's keys while one
//   is open (see `layer`).

import { computed, signal, untracked } from "nsh";
import type { ChoiceList, FilterKind, Filters, SortKey } from "jira";

import type { Layer } from "../shortcuts/action";
import { DEFAULT_SORT, FILTER_FIELD as FIELD, forList, filtersText, hasFilters, NO_FILTERS, saveFilters, saveSort, type Sort } from "./choices";
import type { SessionLike } from "./issues-state";

/** The IDs that the actions of the open menus run: they work while a menu is open, so the mouse and
 * the keyboard run them through the one action list. */
const MENU_ACTIONS = ["list.sort.created", "list.sort.updated", "list.sort.priority", "list.sort.key", "list.sort.due", "list.sort.assignee", "list.sort.reverse", "list.group.status", "list.group.assignee", "list.group.reporter", "list.group.epic", "list.group.due", "list.group.label", "list.filter.clear"] as const;


/** What the filter state needs from the list state. */
export interface FilterDeps {
  /** The view that shows. */
  view: () => string;
  /** The session, if it is open. */
  session: () => SessionLike | null;
  /** Reads the rows again. The old rows stay until the new ones come. */
  reload: () => void;
  /** The change was asked for by the person: scroll the selected issue into view once, when the new rows arrive. */
  wantScroll: () => void;
  /** Moves the keyboard focus to the list. */
  focusList: () => void;
}

/** Makes the sort and filter state. */
export function createListFilter(deps: FilterDeps) {
  const sorts = signal<Record<string, Sort>>({});
  const filters = signal<Record<string, Filters>>({});
  const closedWhileFiltering = signal<Record<string, string[]>>({});
  const filterOpen = signal(false);
  const sortOpen = signal(false);
  /** How the filter menu was opened: by a key or the palette (the focus goes back to the list) or by its button (NSH puts it back on the button). */
  let openedBy: "action" | "button" = "button";

  const sort = computed<Sort>(() => sorts()[deps.view()] ?? DEFAULT_SORT);
  const current = computed<Filters>(() => filters()[deps.view()] ?? NO_FILTERS);
  const active = computed(() => hasFilters(current()));
  const filterClosed = computed(() => closedWhileFiltering()[deps.view()] ?? []);

  function changed() {
    deps.wantScroll();
    deps.reload();
  }

  function resetClosed(view: string) {
    closedWhileFiltering.update((now) => (now[view] === undefined ? now : { ...now, [view]: [] }));
  }

  function setFilters(next: Filters) {
    const view = untracked(deps.view);
    if (filtersText(next) === filtersText(untracked(current))) return;
    filters.update((now) => ({ ...now, [view]: next }));
    saveFilters(view, next);
    resetClosed(view);
    changed();
  }

  function setSort(next: Sort) {
    const view = untracked(deps.view);
    const now = untracked(sort);
    if (now.key === next.key && now.reverse === next.reverse) return;
    sorts.update((all) => ({ ...all, [view]: next }));
    saveSort(view, next);
    changed();
  }

  const controls = {
    /** Sorts by a key. The direction stays. */
    sortBy(key: SortKey) {
      setSort({ key, reverse: untracked(sort).reverse });
    },
    /** Reverses the direction of the sort. */
    reverseSort() {
      const now = untracked(sort);
      setSort({ key: now.key, reverse: !now.reverse });
    },
    /** Adds the value if it is not chosen, removes it if it is. */
    toggle(kind: FilterKind, id: string) {
      const now = untracked(current);
      const field = FIELD[kind];
      const list = now[field];
      setFilters({ ...now, [field]: list.includes(id) ? list.filter((other) => other !== id) : [...list, id] });
    },
    /** Removes one chosen value (the button of a chip). */
    remove(kind: FilterKind, id: string) {
      const now = untracked(current);
      const field = FIELD[kind];
      setFilters({ ...now, [field]: now[field].filter((other) => other !== id) });
    },
    /** Removes every filter of the view. */
    clear() {
      setFilters(NO_FILTERS);
    },
    /** Opens the filter menu from an action. */
    openFilter() {
      openedBy = "action";
      sortOpen.set(false);
      filterOpen.set(true);
    },
    /** The filter menu opened or closed. */
    setFilterOpen(open: boolean) {
      if (open === untracked(filterOpen)) return;
      if (open) {
        openedBy = "button";
        sortOpen.set(false);
      }
      filterOpen.set(open);
      if (!open && openedBy === "action") deps.focusList();
    },
    /** The sort menu opened or closed. */
    setSortOpen(open: boolean) {
      if (open === untracked(sortOpen)) return;
      if (open) filterOpen.set(false);
      sortOpen.set(open);
    },
    /** The rows closed while a filter is on. Never saved. */
    setFilterClosed(ids: string[]) {
      const view = untracked(deps.view);
      closedWhileFiltering.update((now) => ({ ...now, [view]: ids }));
      deps.reload();
    },
    /** The person left the view: what was closed during a filter is forgotten. */
    leaveView(view: string) {
      resetClosed(view);
    },
    /** Reads the choices of one type from Rust: the saved issues of the view, no filter applied.
     * The text is the search. It rejects with Rust's sentence. */
    async choices(kind: FilterKind, text: string): Promise<ChoiceList> {
      const session = deps.session();
      if (session === null) throw new Error("The saved issues are not open.");
      return session.readChoices({ view: untracked(deps.view), kind, selected: untracked(current)[FIELD[kind]], text });
    },
  };

  /** Starts with the choices that were saved. */
  function load(saved: { sorts: Record<string, Sort>; filters: Record<string, Filters> }) {
    sorts.set(saved.sorts);
    // A type that the list does not offer (the timeline's epic) never filters here: it would hide issues with no chip to remove.
    filters.set(Object.fromEntries(Object.entries(saved.filters).map(([view, value]) => [view, forList(value)])));
  }

  /** The layer that the open menus make. Typing in a menu's search field runs no shortcut: while a
   * layer is open the app's keys are removed, except the actions the menus run. */
  const layer = computed<Layer | null>(() => (filterOpen() || sortOpen() ? { id: "list-menu", allow: MENU_ACTIONS } : null));

  /** The sort and the filters of any view, for a trial read of a view that does not show (story 6.1). */
  const of = (view: string): { sort: Sort; filters: Filters } => ({ sort: untracked(sorts)[view] ?? DEFAULT_SORT, filters: untracked(filters)[view] ?? NO_FILTERS });

  return { controls, load, of, sort, filters: current, active, filterClosed, filterOpen: filterOpen as () => boolean, sortOpen: sortOpen as () => boolean, layer };
}

/** The filter and sort state of the list. */
export type ListFilter = ReturnType<typeof createListFilter>;
