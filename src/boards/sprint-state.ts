// The state of Sprint (story 7.3). Rust owns the columns, their limits, the done column, the groups, the cards, the header, the days
// left, the filters' rules, the keyboard targets and every sentence (`Session.prepareSprint`, `sprintCard`, `sprintStep`,
// `sprintFacts`, `sprintChoices`). This file keeps only what a person chose (the sprint, the filters of each board, the selected
// card), the layout of the screen, and the order of the calls.
//
// One session and one sync for all the views (`issues.session`); a view switch starts nothing. The lanes are `List`s of card IDs, and a
// card asks Rust for its data when its List builds it (`cardOf`): only the cards near the screen cost anything. After an update
// the selection follows the card's ID, then a nearby card (Rust: `agile/nav.rs`), and nothing scrolls while the user scrolls.

import { batch, cleanup, computed, effect, signal, untracked } from "nsh";
import type { BoardCard, BoardStepRequest, BoardStepResult, ChoiceList, FilterKind, Filters, SprintQuery, SprintRead } from "jira";

import { accepted, sentence } from "../changes/menu-context";
import { changeTarget } from "../changes/target";
import { FILTER_FIELD, hasFilters, NO_FILTERS } from "../issues/choices";
import { createDisplay } from "../fields/display-state";
import { createDetails } from "../issues/details-state";
import type { DetailsRow } from "../issues/details-host";
import type { Issues } from "../issues/issues-state";
import { createReader } from "../issues/read-loop";
import { createShown } from "../issues/relations-state";
import { createScrollHooks } from "../issues/scroll-hooks";
import { afterFrame, createScrollTrack, type ScrollTrack } from "../issues/scroll-track";
import type { Context, Layer } from "../shortcuts/action";
import { NUMBER_ACTIONS } from "../ui/menu-numbers";
import { boardMode } from "./board-mode";
import { LANE_MAX, LANE_MIN, LANE_W } from "./sizes";
import { createCardDrag } from "./card-drag";
import { createColumnMenu, type ColumnTarget } from "./column-state";
import type { BoardChoice } from "./board-state";

const MAX_TIMER_MS = 2 ** 31 - 1;

export function createSprint(options: { issues: Issues; choice: BoardChoice; active: () => boolean }) {
  const { issues, choice } = options;
  const read = signal<SprintRead | null>(null);
  const readError = signal<string | null>(null);
  const loading = signal(true);
  const selectedId = signal<string | null>(null);
  const selectedIssue = signal<string | null>(null);
  const selectedLane = signal<number | null>(null);
  const selectedIndex = signal<number | null>(null);
  const filterOpen = signal(false);
  /** One tracker for each lane's list, so that two lists never read each other's scroll events. */
  const tracks = new Map<number, ScrollTrack>();
  const trackOf = (lane: number): ScrollTrack => {
    let track = tracks.get(lane);
    if (track === undefined) {
      track = createScrollTrack();
      tracks.set(lane, track);
    }
    return track;
  };
  const scroll = {
    trackOf,
    userScrolling: () => [...tracks.values()].some((track) => track.userScrolling()),
    /** Opens a window in which the scroll events of every lane are the app's own. The function that comes back closes it. */
    ownScroll(): () => void {
      const open = [...tracks.values()];
      open.forEach((track) => track.ownScroll(true));
      return () => open.forEach((track) => track.ownScroll(false));
    },
    /** The board registers how it shows a card (lane number and place). */
    reveal: (_lane: number, _place: number): void => {},
  };
  const focus = {
    main: () => {},
    details: () => {},
    /** The window sets this: the action context that has the keyboard focus. */
    context: (): Context => "sprint",
    /** The window sets this: the layer that has the keys (a menu, the palette, a question), or `null`. */
    layer: (): unknown => null,
  };
  const session = () => issues.session();
  const board = () => choice.board();
  let dirty = false;
  let closed = false;
  let dayTimer: ReturnType<typeof setTimeout> | undefined;
  let staleFor = 0;
  let wanted: string | null = null;
  /** Whether the cards on screen are grouped by person (the choice can be newer). */
  let grouped = false;

  const saved = computed(() => choice.choicesOf(board()));
  const filters = computed<Filters>(() => saved().sprintFilters);
  const pick = computed(() => saved().pick);

  // The "Move to column…" menu (story 8.4, point 3). One card only: the menu keeps the issue ID,
  // the board and the lane it opened with. A change the menu made reads the views again through
  // the engine's change event; this reads Sprint again too, for the new words.
  const column = createColumnMenu(
    {
      session: () => session(),
      close: () => {
        column.closed();
        focus.main();
      },
      openInJira: (key) => void issues.act.openKey(key),
      answered: (answer, title) => {
        if (accepted(answer)) issues.say(sentence(answer), { title });
        request();
      },
      say: (text, options) => issues.say(text, options),
    },
    () => untracked(board),
  );
  /** Whether the column menu is open: while it is, no board action key runs. */
  const columnOpen = (): boolean => column.subject() !== null;

  // ---- reading ----------------------------------------------------------------------------------

  const query = (): SprintQuery =>
    untracked(() => ({
      board: board() ?? 0,
      current: pick().current,
      lastActive: pick().lastActive,
      filters: filters(),
      byPerson: saved().sprintByPerson,
      selected: selectedId(),
      selectedLane: selectedLane(),
      selectedIndex: selectedIndex(),
    }));

  function apply(result: SprintRead, ask: SprintQuery) {
    batch(() => {
      read.set(result);
      readError.set(null);
      loading.set(false);
      // Rust says which card to select: the same card by ID, else a nearby one. A selection made while Rust worked is kept.
      if (untracked(selectedId) === (ask.selected ?? null)) {
        selectedId.set(result.selected ?? null);
        selectedIssue.set(result.selectedIssue ?? null);
        selectedLane.set(result.selectedLane ?? null);
        selectedIndex.set(result.selectedIndex ?? null);
      }
    });
    clearTimeout(dayTimer);
    dayTimer = setTimeout(() => reader.request(), Math.min(MAX_TIMER_MS, Math.max(1000, result.dayEndsInMs + 500)));
    if (wanted !== null) {
      const issue = wanted;
      wanted = null;
      if (untracked(selectedIssue) !== issue) selectIfShown(issue);
    }
  }

  const reader = createReader<SprintQuery, SprintRead>({
    run: (ask) => {
      const open = session();
      return open === null ? Promise.reject(new Error("The saved issues are not open.")) : open.prepareSprint(ask);
    },
    query,
    fresh: (result, ask) => {
      const now = untracked(read);
      return !(now !== null && now.screen.board === ask.board && now.sprint === result.sprint && result.revision < now.revision);
    },
    accept: async (result, ask, current) => {
      if (!current()) return;
      // Only these cards replacing ones that were grouped the other way show the selected card again. So a read that failed, or that
      // came while the user scrolled, leaves nothing behind for a later update.
      const regrouped = untracked(read) !== null && grouped !== ask.byPerson;
      grouped = ask.byPerson;
      if (!regrouped || scroll.userScrolling()) {
        apply(result, ask);
        return;
      }
      // The scroll events that the new items make are the app's own, not the user's (`scroll-track.ts`).
      const done = scroll.ownScroll();
      try {
        apply(result, ask);
        await afterFrame(); // the lists have their new items
        if (!closed) revealSelected();
        await afterFrame();
      } finally {
        done();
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
          selectedLane.set(null);
          selectedIndex.set(null);
          loading.set(true);
        });
        // The card, the columns and any running choice belong to the old board: drop the menu, and
        // a drag (its lane frames are the old board's).
        column.closed();
        drag.cancel();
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

  /** One card, from Rust's memory. It follows every new prepared answer. A new day asks for a new answer, once. */
  function cardOf(id: string): BoardCard | null {
    const now = read();
    const open = untracked(session);
    if (now === null || open === null) return null;
    const card = open.sprintCard(id);
    if (card !== null && card.stale && staleFor !== now.prepared) {
      staleFor = now.prepared;
      queueMicrotask(request);
    }
    return card;
  }

  // ---- selection and keys -------------------------------------------------------------------------

  function selectCard(id: string, card: BoardCard | null) {
    batch(() => {
      selectedId.set(id);
      selectedIssue.set(card?.issueId ?? null);
      selectedLane.set(card?.lane ?? null);
      selectedIndex.set(card?.place ?? null);
    });
    shown.fromSelection(card?.issueId ?? null);
  }
  function select(id: string) {
    selectCard(id, untracked(session)?.sprintCard(id) ?? null);
  }
  function stepRequest(kind: BoardStepRequest["kind"], issue: string | null = null): BoardStepResult | null {
    const now = untracked(read);
    const open = untracked(session);
    if (now === null || open === null) return null;
    const decided = open.sprintStep({ prepared: now.prepared, kind, selected: untracked(selectedId), issue });
    if (decided.stale) {
      request();
      return null;
    }
    return decided;
  }
  function step(kind: BoardStepRequest["kind"]) {
    const decided = stepRequest(kind);
    if (decided?.select === null || decided?.select === undefined) return;
    select(decided.select);
    if (decided.lane !== null && decided.lane !== undefined && decided.index !== null && decided.index !== undefined) scroll.reveal(decided.lane, decided.index);
  }
  function selectIfShown(issue: string): boolean {
    const decided = stepRequest("locate", issue);
    if (decided?.select === null || decided?.select === undefined) return false;
    select(decided.select);
    if (decided.lane !== null && decided.lane !== undefined && decided.index !== null && decided.index !== undefined) scroll.reveal(decided.lane, decided.index);
    return true;
  }

  /** Brings the selected card into view. */
  function revealSelected() {
    const lane = untracked(selectedLane);
    const place = untracked(selectedIndex);
    if (lane !== null && place !== null) scroll.reveal(lane, place);
  }

  // ---- the sprint and the filters -----------------------------------------------------------------

  function chooseSprint(id: number, active: boolean) {
    const board_ = untracked(board);
    if (board_ === null) return;
    const before = untracked(pick);
    choice.patch(board_, { pick: { current: id, lastActive: active ? id : before.lastActive } }, "pick");
    batch(() => {
      selectedId.set(null);
      selectedIssue.set(null);
      selectedLane.set(null);
      selectedIndex.set(null);
    });
    request();
  }
  function setFilters(next: Filters) {
    const id = untracked(board);
    if (id === null) return;
    choice.patch(id, { sprintFilters: next }, "sprintFilters");
    request();
  }
  /** The other columns with status IDs, for "Move to…": never the card's own lane. */
  function columnTargets(): ColumnTarget[] {
    const now = read();
    const open = session();
    const id = selectedId();
    if (now === null || open === null || id === null) return [];
    const lane = open.sprintCard(id)?.lane ?? null;
    return now.lanes
      .filter((one) => one.lane !== lane && one.statusIds.length > 0)
      .map((one) => ({ lane: one.lane, title: one.title, statusIds: [...one.statusIds] }));
  }
  const canColumn = (): boolean => selectedIssue() !== null && columnTargets().length > 0;
  /** Dragging a card to another lane opens "Move to column…" for it, with that column chosen (#34). */
  const drag = createCardDrag({
    laneOf: (id) => untracked(session)?.sprintCard(id)?.lane ?? null,
    drop(id, lane) {
      // The same gate as `m` (`sprint.column`): the Sprint view is on screen, and no menu, dialog or
      // palette has the focus. A drop then does nothing.
      if (!untracked(options.active) || focus.layer() !== null || !["sprint", "details", "relations"].includes(focus.context())) return;
      select(id);
      if (!untracked(canColumn)) return;
      const issue = untracked(selectedIssue);
      const lanes = untracked(columnTargets);
      const target = lanes.find((one) => one.lane === lane);
      if (issue === null) return;
      if (target === undefined) {
        issues.say("That column has no status a card can move to.");
        return;
      }
      column.open({ id: issue, key: keyOf(issue) ?? issue }, lanes);
      column.chooseColumn(target);
    },
  });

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
      return open.sprintChoices({ kind, selected: untracked(filters)[FILTER_FIELD[kind]], text });
    },
  };
  const byPerson = {
    on: () => saved().sprintByPerson,
    toggle() {
      const id = untracked(board);
      if (id === null) return;
      choice.patch(id, { sprintByPerson: !untracked(saved).sprintByPerson }, "sprintByPerson");
      request();
    },
  };
  // The fields that a card shows (story 7.4), kept for each board.
  const display = createDisplay({
    shown: () => saved().sprintFields,
    keep: (next) => {
      const id = untracked(board);
      if (id !== null) choice.patch(id, { sprintFields: next }, "sprintFields");
    },
    ready: () => board() !== null,
    byPerson,
    focusList: () => focus.main(),
  });
  const layer = computed<Layer | null>(() => display.layer() ?? (filterOpen() ? { id: "list-menu", allow: ["list.filter.clear"] } : columnOpen() ? { id: "board-menu", allow: NUMBER_ACTIONS } : choice.layer()));

  // ---- the details pane ---------------------------------------------------------------------------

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
  function keyOf(id: string | null): string | null {
    if (id === null) return null;
    read();
    const found = untracked(session)?.sprintFacts(id);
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

  const mode = computed(() => boardMode({ choice, screen: read()?.screen ?? null, readError: readError(), loading: loading(), status: issues.status() }));

  const controls = {
    /** j and k: the next and the previous card in the lane (Rust's targets). */
    move: (by: 1 | -1) => step(by === 1 ? "next" : "previous"),
    /** Right and left: the next and the previous lane that has a card. */
    right: () => step("right"),
    left: () => step("left"),
    openFilter: filterControls.openFilter,
    clearFilters: filterControls.clear,
    reload: request,
    openInJira: (of?: "shown") => issues.act.openKey(untracked(() => targetKey(of))),
    copyKey: (of?: "shown") => issues.act.copyText(untracked(() => targetKey(of))),
    copyLink: (of?: "shown") => issues.act.copyLink(untracked(() => targetKey(of))),
    openPull: (of?: "shown") => issues.act.openPull(untracked(() => targetId(of)), untracked(() => targetKey(of))),
    openDetails() {
      const id = untracked(selectedIssue);
      if (id === null) return;
      shown.fromSelection(id);
      shown.record();
      focus.details();
    },
    closeDetails: () => focus.main(),
    showMain: () => focus.main(),
    chooseSprint,
    /** A drag of a lane's edge gave this width. Every lane takes it, inside the limits. It is kept for this board. */
    setLaneWidth(width: number) {
      const id = untracked(board);
      if (id !== null) choice.patch(id, { laneWidth: Math.round(Math.min(LANE_MAX, Math.max(LANE_MIN, width))) }, "laneWidth");
    },
    /** Puts the lanes back to their first width. */
    resetLaneWidth() {
      const id = untracked(board);
      if (id !== null) choice.patch(id, { laneWidth: LANE_W }, "laneWidth");
    },
    /** Opens "Move to column…" for the selected card: one card only. */
    openColumn() {
      const issue = untracked(selectedIssue);
      if (issue === null) return;
      const lanes = columnTargets();
      if (lanes.length === 0) return;
      column.open({ id: issue, key: keyOf(issue) ?? issue }, lanes);
    },
  };

  return {
    controls,
    display,
    revealSelected,
    laneWidth: () => saved().laneWidth,
    filter: { controls: filterControls, filterOpen: filterOpen as () => boolean, active: () => hasFilters(filters()), filters: filters as () => Filters, layer },
    filterInfo: () => read()?.filters,
    read: read as () => SprintRead | null,
    readError: readError as () => string | null,
    mode,
    choice,
    selectedId: selectedId as () => string | null,
    selectedIssue: selectedIssue as () => string | null,
    /** The "Move to column…" menu: one card, then Rust's list, then the person's choice. */
    column,
    canColumn,
    drag,
    cardOf,
    select,
    focus,
    scroll,
    details,
    shown,
    rowOf: (id: string): DetailsRow | null => {
      read();
      return untracked(session)?.sprintFacts(id) ?? null;
    },
    inRows: (id: string) => {
      read();
      return stepRequest("locate", id)?.select !== undefined && stepRequest("locate", id)?.select !== null;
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
    canToggle: () => false,
    canRefresh: () => targetId() !== null,
    refreshTarget,
    selectIfShown,
    preselect(issue: string) {
      if (untracked(read) === null) wanted = issue;
    },
    isActive: () => options.active(),
  };
}

export type Sprint = ReturnType<typeof createSprint>;
