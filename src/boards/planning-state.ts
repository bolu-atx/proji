// The state of Planning (story 7.2). Rust owns the groups, the rows, their order, the totals, the epics, the filters' rules,
// the keyboard targets and every sentence (`Session.preparePlanning`, `planningItem`, `planningStep`, `planningFacts`,
// `planningChoices`). This file keeps only what a person chose (the closed groups and the filters of each board, the selected
// item), the layout of the screen, and the order of the calls.
//
// The window has ONE session and ONE sync schedule (`issues.session`). A view switch only flips `active`: it opens nothing and
// starts no sync, and the saved data shows at once because the board is prepared from SQLite, never from the network.
//
// Scrolling. The list is one `List` of item IDs (a few kilobytes for 2,000 issues). A row asks Rust for its item when the List
// builds it (`itemOf`), so only the rows near the screen cost anything, and a scroll event costs nothing here.

import { batch, cleanup, computed, effect, signal, untracked } from "nsh";
import type { BoardStepRequest, BoardStepResult, ChoiceList, FilterKind, Filters, PlanItem, PlanningMoveKind, PlanningQuery, PlanningRead } from "jira";

import { changeTarget } from "../changes/target";
import { FILTER_FIELD, hasFilters, NO_FILTERS } from "../issues/choices";
import { createDetails } from "../issues/details-state";
import type { DetailsRow } from "../issues/details-host";
import type { Issues } from "../issues/issues-state";
import { createReader } from "../issues/read-loop";
import { createShown } from "../issues/relations-state";
import { createScrollHooks } from "../issues/scroll-hooks";
import { createScrollTrack } from "../issues/scroll-track";
import type { Context, Layer } from "../shortcuts/action";
import { boardMode } from "./board-mode";
import type { BoardChoice } from "./board-state";

const MAX_TIMER_MS = 2 ** 31 - 1;

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

export function createPlanning(options: { issues: Issues; choice: BoardChoice; active: () => boolean }) {
  const { issues, choice } = options;
  const read = signal<PlanningRead | null>(null);
  const readError = signal<string | null>(null);
  const loading = signal(true);
  const selectedId = signal<string | null>(null);
  const selectedIssue = signal<string | null>(null);
  const filterOpen = signal(false);
  /** The rows chosen for a move: row IDs, never positions. Rows that are gone are dropped on the next read, never replaced. */
  const selection = signal<string[]>([]);
  /** The "Move to…" menu. */
  const moveMenu = signal(false);
  /** One press sends at most one request: while a move runs, no second one starts. */
  let moving = false;
  const scroll = { track: createScrollTrack(), hooks: createScrollHooks() };
  const focus = { main: () => {}, details: () => {}, /** The window sets this: the action context that has the keyboard focus. */ context: (): Context => "planning" };
  const session = () => issues.session();
  const board = () => choice.board();
  let dirty = false;
  let closed = false;
  let dayTimer: ReturnType<typeof setTimeout> | undefined;
  let staleFor = 0; // the prepared number that already asked for a new read because of a new day
  /** An issue to select when the first read arrives (the selection that the person had in the other view). */
  let wanted: string | null = null;
  let scrollToSelection = false;

  const saved = computed(() => choice.choicesOf(board()));
  const filters = computed<Filters>(() => saved().planningFilters);
  const collapsed = computed<string[]>(() => saved().closed);
  const indexOf = (id: string | null): number | null => {
    const items = untracked(read)?.items;
    const at = id === null || items === undefined ? -1 : items.indexOf(id);
    return at < 0 ? null : at;
  };

  // ---- reading ----------------------------------------------------------------------------------

  const query = (): PlanningQuery =>
    untracked(() => ({
      board: board() ?? 0,
      filters: filters(),
      collapsed: collapsed(),
      selected: selectedId(),
      selectedIndex: indexOf(selectedId()),
    }));

  function apply(result: PlanningRead, ask: PlanningQuery) {
    batch(() => {
      read.set(result);
      readError.set(null);
      loading.set(false);
      // Rust says which item to select. A selection the person made while Rust worked is kept.
      if (untracked(selectedId) === (ask.selected ?? null)) {
        selectedId.set(result.selected ?? null);
        selectedIssue.set(result.selectedIssue ?? null);
      }
      // Rows that are gone are dropped from the move selection, never replaced by others.
      const keep = new Set(result.items);
      const next = untracked(selection).filter((id) => keep.has(id));
      if (next.length !== untracked(selection).length) selection.set(next);
    });
    clearTimeout(dayTimer);
    dayTimer = setTimeout(() => reader.request(), Math.min(MAX_TIMER_MS, Math.max(1000, result.dayEndsInMs + 500)));
    if (wanted !== null) {
      const issue = wanted;
      wanted = null;
      if (untracked(selectedId) === null || untracked(selectedIssue) !== issue) selectIfShown(issue);
    }
  }

  const reader = createReader<PlanningQuery, PlanningRead>({
    run: (ask) => {
      const open = session();
      return open === null ? Promise.reject(new Error("The saved issues are not open.")) : open.preparePlanning(ask);
    },
    query,
    fresh: (result, ask) => {
      const now = untracked(read);
      return !(now !== null && now.screen.board === ask.board && result.revision < now.revision);
    },
    accept: async (result, ask, current) => {
      await scroll.hooks.preserveAnchor(() => apply(result, ask), current);
      if (scrollToSelection && current()) {
        scrollToSelection = false;
        void scroll.hooks.reveal(untracked(selectedId));
      }
    },
    failed: (text) => {
      readError.set(text);
      loading.set(false);
    },
  });

  function request() {
    if (untracked(board) === null || session() === null) return;
    reader.request();
  }

  // The data is prepared when Planning is on screen and the board is chosen, and again after a change that came while it was not.
  effect(() => {
    const id = board();
    const on = options.active();
    const ready = choice.loaded() && session() !== null;
    untracked(() => {
      if (id === null) {
        read.set(null);
        return;
      }
      if (read() !== null && read()!.screen.board !== id) {
        batch(() => {
          read.set(null);
          selectedId.set(null);
          selectedIssue.set(null);
          selection.set([]);
          loading.set(true);
        });
      }
      if (!on || !ready) return;
      if (read() === null || dirty) {
        dirty = false;
        request();
      }
    });
  });
  const stopChange = issues.onChange(() => {
    if (untracked(options.active)) request();
    else dirty = true;
  });

  /** One item, from Rust's memory. It follows every new prepared answer. A new day asks for a new answer, once. */
  function itemOf(id: string): PlanItem | null {
    const now = read();
    const open = untracked(session);
    if (now === null || open === null) return null;
    const item = open.planningItem(id);
    if (item !== null && item.stale && staleFor !== now.prepared) {
      staleFor = now.prepared;
      queueMicrotask(request);
    }
    return item;
  }

  // ---- selection and keys -------------------------------------------------------------------------

  function select(id: string) {
    const item = untracked(session)?.planningItem(id) ?? null;
    batch(() => {
      selectedId.set(id);
      selectedIssue.set(item?.issueId ?? null);
    });
    // A press on the selected row shows it again, also when the pane shows an issue that this view does not.
    shown.fromSelection(item?.issueId ?? null);
  }
  function selectAndShow(id: string) {
    select(id);
    void scroll.hooks.reveal(id);
  }
  function stepRequest(kind: BoardStepRequest["kind"], issue: string | null = null): BoardStepResult | null {
    const now = untracked(read);
    const open = untracked(session);
    if (now === null || open === null) return null;
    const decided = open.planningStep({ prepared: now.prepared, kind, selected: untracked(selectedId), issue });
    if (decided.stale) {
      request();
      return null;
    }
    return decided;
  }
  function step(kind: BoardStepRequest["kind"]) {
    const decided = stepRequest(kind);
    if (decided === null) return;
    if (decided.toggle !== null && decided.toggle !== undefined) setOpen(decided.toggle.id, decided.toggle.open);
    if (decided.select !== null && decided.select !== undefined) selectAndShow(decided.select);
  }
  // ---- move selection and moves (story 8.4) ---------------------------------------------------------

  /** Whether a row is chosen for a move. */
  const isSelected = (id: string): boolean => selection().includes(id);
  /** The rows a move acts on: the selection, or the highlighted row. IDs only, never positions.
   * Group headers, empty sentences and rows that are not saved never move. */
  function moveRows(): string[] {
    const now = untracked(read);
    const open = untracked(session);
    if (now === null || open === null) return [];
    const kept = new Set(now.items);
    const highlighted = untracked(selectedId);
    const use = untracked(selection).filter((id) => kept.has(id));
    const rows = (use.length > 0 ? use : highlighted === null ? [] : [highlighted]).filter((id) => kept.has(id));
    return rows.filter((id) => {
      const item = open.planningItem(id);
      return item?.row !== null && item?.row !== undefined && !item.row.unavailable;
    });
  }
  /** Adds the highlighted row to the move selection, or removes it. Only issue rows can be chosen.
   * A row of another group starts a new selection: one move holds one group. */
  function toggleSelect() {
    const id = untracked(selectedId);
    const open = untracked(session);
    if (id === null || open === null) return;
    if (open.planningItem(id)?.row === null || open.planningItem(id)?.row === undefined) return;
    const group = id.split("/")[0];
    const kept = untracked(selection);
    if (kept.length > 0 && kept[0]!.split("/")[0] !== group) {
      selection.set([id]);
      return;
    }
    selection.set(kept.includes(id) ? kept.filter((one) => one !== id) : [...kept, id]);
  }
  const canToggleSelect = (): boolean => {
    const id = untracked(selectedId);
    const open = untracked(session);
    if (id === null || open === null) return false;
    const row = open.planningItem(id)?.row;
    return row !== null && row !== undefined && !row.unavailable;
  };
  /** One press sends at most one request: while a move runs, no second one starts. After any
   * answer the boards read again through the existing path (`request`). */
  async function runMove(kind: PlanningMoveKind, toPlace?: string) {
    if (moving) return;
    const now = untracked(read);
    const open = untracked(session);
    if (now === null || open === null) return;
    const rows = moveRows();
    if (rows.length === 0) return;
    const available = open.changesAvailable();
    if (!available.available) {
      choice.say(available.text ?? "Changes to Jira are not available here.");
      return;
    }
    const built = open.planningMove({ prepared: now.prepared, revision: now.revision, rows, kind, toPlace: toPlace ?? null });
    if (built.stale) {
      choice.say(`${built.title}. ${built.whatToDo}`);
      request();
      return;
    }
    if (built.request === null || built.request === undefined) {
      choice.say(`${built.title}. ${built.whatToDo}`);
      return;
    }
    moving = true;
    try {
      const answer = await open.moveIssues(built.request);
      if (closed) return;
      choice.say(answer.summary);
    } catch (error) {
      if (!closed) choice.say(message(error));
    } finally {
      moving = false;
      if (!closed) request();
    }
  }
  /** The other groups of this board, for "Move to…": Rust's place text and titles. Every Planning
   * group (active sprints, future sprints, the backlog) can be a target: none is a closed sprint. */
  function moveTargets(): { place: string; title: string }[] {
    const now = untracked(read);
    const open = untracked(session);
    if (now === null || open === null) return [];
    const groupOf = (id: string) => id.split("/")[0];
    const here = [...new Set(moveRows().map(groupOf))];
    const targets: { place: string; title: string }[] = [];
    for (const id of now.groups) {
      const item = open.planningItem(id);
      const group = item?.group;
      if (group === null || group === undefined) continue;
      if (here.includes(group.id)) continue;
      targets.push({ place: group.place, title: group.title });
    }
    return targets;
  }
  const canMoveTo = (): boolean => moveRows().length > 0 && moveTargets().length > 0;

  /** Where an issue's row is among the rows that show now: its item ID, or `null`. */
  const locate = (issue: string): string | null => stepRequest("locate", issue)?.select ?? null;
  function selectIfShown(issue: string): boolean {
    const id = locate(issue);
    if (id === null) return false;
    selectAndShow(id);
    return true;
  }

  // ---- closed groups and filters ------------------------------------------------------------------

  function setClosed(next: string[]) {
    const id = untracked(board);
    if (id === null) return;
    choice.patch(id, { closed: next }, "closed");
    request();
  }
  function setOpen(group: string, open: boolean) {
    const now = untracked(collapsed);
    setClosed(open ? now.filter((one) => one !== group) : now.includes(group) ? now : [...now, group]);
  }
  function setFilters(next: Filters) {
    const id = untracked(board);
    if (id === null) return;
    choice.patch(id, { planningFilters: next }, "planningFilters");
    scrollToSelection = true;
    request();
  }
  const filterControls = {
    toggle(kind: FilterKind, id: string) {
      const now = untracked(filters);
      const field = FILTER_FIELD[kind];
      const list = now[field];
      setFilters({ ...now, [field]: list.includes(id) ? list.filter((other) => other !== id) : [...list, id] });
    },
    remove(kind: FilterKind, id: string) {
      const now = untracked(filters);
      const field = FILTER_FIELD[kind];
      setFilters({ ...now, [field]: now[field].filter((other) => other !== id) });
    },
    clear() {
      setFilters(NO_FILTERS);
    },
    openFilter() {
      filterOpen.set(true);
    },
    setFilterOpen(open: boolean) {
      if (open === untracked(filterOpen)) return;
      filterOpen.set(open);
      if (!open) focus.main();
    },
    async choices(kind: FilterKind, text: string): Promise<ChoiceList> {
      const open = session();
      if (open === null) throw new Error("The saved issues are not open.");
      return open.planningChoices({ kind, selected: untracked(filters)[FILTER_FIELD[kind]], text });
    },
  };
  const layer = computed<Layer | null>(() => (filterOpen() ? { id: "list-menu", allow: ["list.filter.clear"] } : moveMenu() ? { id: "board-menu", allow: [] } : choice.layer()));

  // ---- the details pane ---------------------------------------------------------------------------

  /** The pane is in use only while Planning shows: nothing else reads relationships, fetches details or adds a step. */
  const paneOn = () => options.active() && read() !== null;
  const shown = createShown({
    session: () => session(),
    selected: () => selectedIssue(),
    revision: () => read()?.revision ?? 0,
    showInList: (id) => Promise.resolve(selectIfShown(id)),
    focusDetails: () => focus.details(),
    enabled: paneOn,
  });
  const details = createDetails({ session: () => session(), target: shown.id, revision: () => read()?.revision ?? 0, enabled: paneOn });
  const inDetails = () => focus.context() === "details" || focus.context() === "relations";
  const targetId = (of?: "shown"): string | null => (of === "shown" || inDetails() ? shown.id() : selectedIssue());
  /** The key of an issue: Rust's facts, or what the relationships say if the board does not hold it. */
  function keyOf(id: string | null): string | null {
    if (id === null) return null;
    read();
    const found = untracked(session)?.planningFacts(id);
    if (found !== null && found !== undefined) return found.key;
    return shown.id() === id ? (shown.relations()?.subject.openKey ?? shown.provisional()?.openKey ?? null) : null;
  }
  const targetKey = (of?: "shown") => keyOf(targetId(of));
  function refreshTarget() {
    const open = session();
    const id = untracked(targetId);
    if (open === null || id === null) return;
    if (id === untracked(shown.id)) details.refresh();
    else void open.refreshDetails(id, true).catch(() => {});
  }

  cleanup(() => {
    closed = true;
    reader.close();
    stopChange();
    clearTimeout(dayTimer);
  });

  // ---- what the screen shows ----------------------------------------------------------------------

  const mode = computed(() => boardMode({ choice, screen: read()?.screen ?? null, readError: readError(), loading: loading(), status: issues.status() }));

  const controls = {
    move: (by: 1 | -1) => step(by === 1 ? "next" : "previous"),
    toggle: () => step("toggle"),
    right: () => step("right"),
    left: () => step("left"),
    openAll: () => setClosed([]),
    closeAll: () => setClosed(untracked(read)?.groups.slice() ?? []),
    openFilter: filterControls.openFilter,
    clearFilters: filterControls.clear,
    reload: request,
    openInJira: (of?: "shown") => issues.act.openKey(untracked(() => targetKey(of))),
    copyKey: (of?: "shown") => issues.act.copyText(untracked(() => targetKey(of))),
    /** Enter: the keyboard focus goes to the details pane. */
    openDetails() {
      const id = untracked(selectedIssue);
      if (id === null) return;
      shown.fromSelection(id);
      shown.record();
      focus.details();
    },
    /** Esc clears the move selection first, before it goes back to the list. */
    closeDetails() {
      if (untracked(selection).length > 0) {
        selection.set([]);
        return;
      }
      focus.main();
    },
    showMain: () => focus.main(),
    /** Moves the rows up, down, to the top or to the bottom of their group. */
    moveUp: () => void runMove("up"),
    moveDown: () => void runMove("down"),
    moveFirst: () => void runMove("first"),
    moveLast: () => void runMove("last"),
    /** Opens the "Move to…" menu. */
    openMoveTo() {
      if (!canMoveTo()) return;
      moveMenu.set(true);
    },
    /** Closes the "Move to…" menu and moves the keyboard focus to the main area. */
    closeMoveTo() {
      if (!untracked(moveMenu)) return;
      moveMenu.set(false);
      focus.main();
    },
    /** Moves the rows to another group. */
    moveToPlace: (place: string) => {
      moveMenu.set(false);
      void runMove("place", place);
    },
    /** The epic of the sidebar: filters by it (a second press removes it). `null` is "All epics". */
    chooseEpic(filter: string | null) {
      const now = untracked(filters);
      if (filter === null) setFilters({ ...now, epics: [] });
      else setFilters({ ...now, epics: now.epics.includes(filter) ? now.epics.filter((one) => one !== filter) : [filter] });
    },
  };

  return {
    controls,
    filter: { controls: filterControls, filterOpen: filterOpen as () => boolean, active: () => hasFilters(filters()), filters: filters as () => Filters, layer },
    filterInfo: () => read()?.filters,
    read: read as () => PlanningRead | null,
    readError: readError as () => string | null,
    mode,
    choice,
    selectedId: selectedId as () => string | null,
    selectedIssue: selectedIssue as () => string | null,
    /** The rows chosen for a move. */
    selection: selection as () => string[],
    /** Whether a row is chosen for a move. */
    isSelected,
    toggleSelect,
    canToggleSelect,
    /** Whether a rank move can start on the rows. */
    canMove: () => moveRows().length > 0,
    canMoveTo,
    /** The other groups of this board, for "Move to…". */
    moveTargets,
    moveMenu: moveMenu as () => boolean,
    itemOf,
    select,
    /** Opens or closes a group by its arrow, and moves the focus to the list. */
    toggleByArrow(id: string) {
      select(id);
      focus.main();
      step("toggle");
    },
    focus,
    scroll,
    details,
    shown,
    /** The words about an issue that the pane shows before its details are here: Rust's facts. */
    rowOf: (id: string): DetailsRow | null => {
      read();
      return untracked(session)?.planningFacts(id) ?? null;
    },
    inRows: (id: string) => {
      read();
      return locate(id) !== null;
    },
    selectedRow: () => null,
    hasShownKey: () => targetKey("shown") !== null,
    hasIssue: () => selectedIssue() !== null,
    hasTarget: () => targetKey() !== null,
    /** The issue the change screens act on, like "Open in Jira": saved, with a key (stories 8.1 to 8.3). */
    target: (of?: "shown") => changeTarget(targetId(of), targetKey(of), shown),
    /** The window's change screens: the pane draws the changes of its shown issue from them. */
    changes: issues.changes,
    hasFilters: () => hasFilters(filters()),
    canToggle: () => selectedId() !== null && selectedIssue() === null,
    canRefresh: () => targetId() !== null,
    refreshTarget,
    selectIfShown,
    /** The window carries a selection from another view: it is selected when the first read arrives, if Planning shows it. */
    preselect(issue: string) {
      if (untracked(read) === null) wanted = issue;
    },
    isActive: () => options.active(),
    revealSelected: () => void scroll.hooks.reveal(untracked(selectedId)),
  };
}

export type Planning = ReturnType<typeof createPlanning>;
