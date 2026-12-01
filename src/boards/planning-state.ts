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
import type { BoardStepRequest, BoardStepResult, ChoiceList, FilterKind, Filters, MoveAnswer, PlanItem, PlanningMoveKind, PlanningQuery, PlanningRead } from "jira";

import { unknownResult } from "../changes/menu-context";
import { changeTarget } from "../changes/target";
import { FILTER_FIELD, hasFilters, NO_FILTERS } from "../issues/choices";
import { createDisplay } from "../fields/display-state";
import { columnsWidth, fitting } from "../fields/fields";
import { createDetails } from "../issues/details-state";
import type { DetailsRow } from "../issues/details-host";
import type { Issues } from "../issues/issues-state";
import { createReader } from "../issues/read-loop";
import { createShown } from "../issues/relations-state";
import { createScrollHooks } from "../issues/scroll-hooks";
import { createScrollTrack } from "../issues/scroll-track";
import type { Context, Layer } from "../shortcuts/action";
import { boardMode } from "./board-mode";
import { LABELS_MIN_WIDTH } from "../issues/sizes";
import { addMoveResult, canClearMoveResult, isUnclear } from "./move-result";

/** A move inside the rows' own group. */
export type RankKind = Exclude<PlanningMoveKind, "place">;
import type { BoardChoice } from "./board-state";

const MAX_TIMER_MS = 2 ** 31 - 1;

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
  /** The width of the list, in points. */
  const listWidth = signal(0);
  /** The thrown error of a move, for the BOARD it was sent from, until the person dismisses it. A
   * move belongs to the board it was built for: its error never shows as another board's. */
  const moveErrors = signal<Record<number, string>>({});
  /** The last move answer that was not all done, for the BOARD it was sent from: Rust's summary and
   * each issue's words, until the person dismisses them. A `done` answer clears that board's entry,
   * unless an older banner is still about an unclear change, and only says its summary. A board
   * switch keeps it (the newest one for each board), and it shows only on its own board. */
  const moveResults = signal<Record<number, readonly MoveAnswer[]>>({});
  /** One press sends at most one request: while a move runs, no second one starts. A signal, so
   * that every enabled check, button and palette row follows it (the keyboard, the mouse and the
   * palette then agree that the move actions are off). */
  const moving = signal(false);
  /** True from the send to the end of its answer. Nothing else resets it, not even a board switch. */
  let sending = false;
  /** A move was answered: `moving` stays true until a prepared read that STARTED after the answer
   * arrives (point 4), so `planningMove` cannot build a second request from the old order. */
  let awaitingReread = false;
  /** The number of prepared reads that have STARTED, and the one being accepted (`thisReadStart`).
   * A move unlocks only on a read whose start is newer than `rereadFrom`: a read that started
   * BEFORE the send, even one that ends after the answer, was prepared from the old order and must
   * never unlock a move. */
  let readStarts = 0;
  let thisReadStart = 0;
  let rereadFrom = 0;
  /** What the "Move to…" menu opened with: the row IDs, their group, the board ID and the list of
   * targets. The choice sends exactly these rows, never fewer. Declared here so the board-switch
   * effect above can drop it. */
  interface MoveSnapshot {
    rows: string[];
    group: string;
    board: number;
    targets: { place: string; title: string }[];
  }
  let moveSnapshot: MoveSnapshot | null = null;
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
  /** The move error of the board on screen, or `null`. */
  const moveError = (): string | null => {
    const id = board();
    return id === null ? null : (moveErrors()[id] ?? null);
  };
  /** The move results of the board on screen, the newest first (`addMoveResult` has the rule). */
  const results = (): readonly MoveAnswer[] => {
    const id = board();
    return id === null ? [] : (moveResults()[id] ?? []);
  };
  /** A done move clears the board's results, except the ones that are unclear: each stays until
   * the person dismisses it or its change is no longer unclear. When the open changes are not
   * known, they stay too. */
  async function clearDoneMoveResult(id: number) {
    setMoveResults(id, (kept) => kept.filter(isUnclear));
    const open = untracked(session);
    for (const old of untracked(moveResults)[id] ?? []) {
      if (!old.localId || open === null || !(await canClearMoveResult(old.localId, () => open.readChanges("")))) continue;
      if (closed) return;
      // By the object: a newer result that came while the read ran stays.
      setMoveResults(id, (kept) => kept.filter((one) => one !== old));
    }
  }
  /** Changes the results of one board; other boards keep theirs. */
  function setMoveResults(id: number, change: (kept: readonly MoveAnswer[]) => readonly MoveAnswer[]) {
    moveResults.update((all) => ({ ...all, [id]: change(all[id] ?? []) }));
  }
  /** The same for the thrown-error message. */
  function setMoveError(id: number, text: string | null) {
    moveErrors.update((all) => {
      const next = { ...all };
      if (text === null) delete next[id];
      else next[id] = text;
      return next;
    });
  }
  const indexOf = (id: string | null): number | null => {
    const items = untracked(read)?.items;
    const at = id === null || items === undefined ? -1 : items.indexOf(id);
    return at < 0 ? null : at;
  };

  // ---- reading ----------------------------------------------------------------------------------

  const query = (): PlanningQuery => {
    thisReadStart = ++readStarts;
    return untracked(() => ({
      board: board() ?? 0,
      filters: filters(),
      collapsed: collapsed(),
      byPerson: saved().byPerson,
      selected: selectedId(),
      selectedIndex: indexOf(selectedId()),
    }));
  };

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
      // Only a read that STARTED after the move's answer may unlock moves: a read that started
      // before the send can end after the answer and still hold the old order.
      if (awaitingReread && thisReadStart > rereadFrom) {
        awaitingReread = false;
        moving.set(false);
      }
      if (scrollToSelection && current()) {
        scrollToSelection = false;
        void scroll.hooks.reveal(untracked(selectedId));
      }
    },
    failed: (text) => {
      // The old rows stay on screen. A move that waits for a newer read stays locked, and only a
      // good, newer read unlocks it: say why in the words that already show a failed read.
      readError.set(moving() || awaitingReread ? `${text} Moves stay locked until this board is read again: refresh this board to try again.` : text);
      loading.set(false);
    },
  });

  /** Asks for a new prepared read. True when one was really asked for (so `accept` will run). */
  function request(): boolean {
    if (untracked(board) === null || session() === null) return false;
    reader.request();
    return true;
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
          moveMenu.set(false);
          loading.set(true);
        });
        // The rows and the targets belong to the old board: drop them, so no choice can send them.
        // An ANSWERED move no longer blocks this board. A move that is still being sent does.
        // The move results and errors belong to the board they were sent from: they stay, and show
        // again when that board is back.
        moveSnapshot = null;
        moving.set(sending);
        awaitingReread = false;
      }
      if (!on || !ready) return;
      // A failed read keeps the old rows: retry it when the view comes back and a move waits for it.
      if (read() === null || dirty || (readError() !== null && awaitingReread)) {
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
   * Nothing is filtered out here: a chosen row that cannot move refuses the whole request with
   * ready words, so a move never sends fewer rows than were chosen. This, `isMoveRow`, `canMove`, `canMoveTo`,
   * `canToggleSelect` and `moveTargets` read signals WITH tracking: the button and the hints follow them. */
  function moveCandidates(): string[] {
    const now = read();
    if (now === null) return [];
    const kept = new Set(now.items);
    const highlighted = selectedId();
    const use = selection().filter((id) => kept.has(id));
    const rows = use.length > 0 ? use : highlighted === null ? [] : [highlighted];
    return rows.filter((id) => kept.has(id));
  }
  /** True for an issue row (not a group header or an empty sentence). An unavailable row counts:
   * choosing it refuses with words instead of sending without it. */
  const isMoveRow = (id: string): boolean => {
    const item = session()?.planningItem(id);
    return item?.row !== null && item?.row !== undefined;
  };
  /** The group of the chosen rows, or `null` when they hold more than one or none. */
  const candidateGroup = (): string | null => {
    const groups = [...new Set(moveCandidates().map((id) => id.split("/")[0]))];
    return groups.length === 1 ? (groups[0] ?? null) : null;
  };
  /** Adds the highlighted row to the move selection, or removes it. Only rows that are saved can
   * be chosen: an unavailable row is refused. A row of another group starts a new selection: one
   * move holds one group. */
  function toggleSelect() {
    // A move is locked or being sent: the keyboard, the palette and the row's own control all
    // refuse, so nothing changes the rows that the next move would use.
    if (moving()) return;
    const id = untracked(selectedId);
    const open = untracked(session);
    if (id === null || open === null) return;
    const row = open.planningItem(id)?.row;
    if (row === null || row === undefined || row.unavailable) return;
    const group = id.split("/")[0];
    const kept = untracked(selection);
    if (kept.length > 0 && kept[0]!.split("/")[0] !== group) {
      selection.set([id]);
      return;
    }
    selection.set(kept.includes(id) ? kept.filter((one) => one !== id) : [...kept, id]);
  }
  const canToggleSelect = (): boolean => {
    if (moving()) return false;
    const id = selectedId();
    const open = session();
    if (id === null || open === null) return false;
    const row = open.planningItem(id)?.row;
    return row !== null && row !== undefined && !row.unavailable;
  };
  /** One press sends at most one request: while a move runs, no second one starts. `savedRows`
   * sends exactly those rows (the "Move to…" choice); otherwise the selection or the highlighted
   * row. After any answer the boards read again through the existing path (`request`). */
  async function runMove(kind: PlanningMoveKind, toPlace?: string, savedRows?: string[]) {
    if (moving()) return;
    const now = untracked(read);
    const open = untracked(session);
    if (now === null || open === null) return;
    // The rows chosen then, with the prepared number and the revision of NOW: Rust refuses them
    // all when one is gone, so fewer rows are never sent.
    const rows = savedRows ?? moveCandidates();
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
    moving.set(true);
    sending = true;
    // The board this move was built for: its answer, result and error belong to it, never to a
    // board the person switched to while it ran.
    const sentBoard = now.screen.board;
    try {
      const answer = await open.moveIssues(built.request);
      // The answer shows at once: the refresh below can take seconds. When every issue moved, the
      // summary is enough. Otherwise the summary and each issue's words show in the results until
      // the person dismisses them; the change itself is found from any of its issues and from the
      // list of open changes, by its local ID.
      if (!closed) {
        // No answer ever hides an older move of this board that is still unclear.
        if (answer.outcome === "done") await clearDoneMoveResult(sentBoard);
        else setMoveResults(sentBoard, (kept) => addMoveResult(kept, answer));
        choice.say(answer.summary);
      }
      if (answer.outcome === "done" || answer.outcome === "partial") {
        // The existing board refresh: a read of this board only, never a write. It brings the new
        // words. It says its own sentence first, and the answer is said after, so a failed refresh
        // never hides the answer. Only the board that moved refreshes: another chosen board reads
        // through the change event.
        if (untracked(board) === sentBoard) await choice.controls.refresh();
      }
      // `closed` only skips what is Planning's own: the notice and the new prepare. Other views
      // read again through the engine's change event, which the sent move fires.
      if (!closed) choice.say(answer.summary);
    } catch (error) {
      // A thrown error may come AFTER the request was sent: the result is not known, and proji
      // will not send it again, so there is nothing to offer. The message stays for its board
      // until the person dismisses it: no read clears it.
      if (!closed) {
        const text = unknownResult(error);
        setMoveError(sentBoard, text);
        choice.say(text);
      }
    } finally {
      sending = false;
      // `moving` stays true until a prepared read that STARTED after this answer arrives (see
      // `accept`): a second press cannot build another request from the old order, also after a
      // late answer, and an older read that ends after it never unlocks it.
      rereadFrom = readStarts;
      awaitingReread = !closed && request();
      if (!awaitingReread) moving.set(false);
    }
  }
  /** The other groups of this board, for "Move to…": Rust's place text and titles. Every Planning
   * group (active sprints, future sprints, the backlog) can be a target: none is a closed sprint.
   * While the menu is open the targets it opened with show, even if the board changed behind it. */
  function moveTargets(): { place: string; title: string }[] {
    const now = read();
    const open = session();
    if (now === null || open === null) return [];
    const snap = moveSnapshot;
    if (moveMenu() && snap !== null && snap.board === board()) return snap.targets;
    const here = candidateGroup();
    const targets: { place: string; title: string }[] = [];
    for (const id of now.groups) {
      const item = open.planningItem(id);
      const group = item?.group;
      if (group === null || group === undefined) continue;
      if (here !== null && group.id === here) continue;
      targets.push({ place: group.place, title: group.title });
    }
    return targets;
  }
  /** Why the rows ON SCREEN cannot be reordered, in Rust's words, or `null`. Not the newest choice: its rows may not be here yet. */
  const rankOff = (): string | null => read()?.rankOff ?? null;
  const canMove = (): boolean => {
    if (moving() || rankOff() !== null) return false;
    const rows = moveCandidates();
    return rows.length > 0 && rows.every(isMoveRow);
  };
  const canMoveTo = (): boolean => {
    if (moving()) return false;
    const rows = moveCandidates();
    return rows.length > 0 && rows.every(isMoveRow) && candidateGroup() !== null; // also with no other group: the menu has the moves inside the group
  };

  /** Whether a result's change can be checked or closed now: it is unclear and nothing works on it. */
  const resultReady = (result: MoveAnswer): boolean => {
    const changes = issues.changes();
    return result.localId != null && changes !== null && isUnclear(result) && !changes.busy().includes(result.localId);
  };
  /** The result that the check and close actions act on: the first one on screen that can be. */
  const readyResult = (): MoveAnswer | undefined => results().find(resultReady);
  /** A result to dismiss: the banner shows one for this board (also one with no change). */
  const canResultDismiss = (): boolean => moveError() !== null || results().length > 0;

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
  const byPerson = {
    on: () => saved().byPerson,
    toggle() {
      const id = untracked(board);
      if (id === null) return;
      choice.patch(id, { byPerson: !untracked(saved).byPerson }, "byPerson");
      scrollToSelection = true;
      request();
    },
  };
  // The fields that a row shows (story 7.4), kept for each board.
  const display = createDisplay({
    shown: () => saved().planningFields,
    keep: (next) => {
      const id = untracked(board);
      if (id !== null) choice.patch(id, { planningFields: next }, "planningFields");
    },
    ready: () => board() !== null,
    byPerson,
    focusList: () => focus.main(),
  });
  const columns = computed(() => fitting(display.shown(), listWidth()));
  const layer = computed<Layer | null>(() => display.layer() ?? (filterOpen() ? { id: "list-menu", allow: ["list.filter.clear"] } : moveMenu() ? { id: "board-menu", allow: [] } : choice.layer()));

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
    /** Esc clears the move selection first, then goes back to the list. It never dismisses the words for an unknown result. */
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
    /** The four moves inside the group, from the menu: with the rows that it opened with, like a choice of a group. */
    moveInGroup(kind: RankKind) {
      const snap = moveSnapshot;
      moveMenu.set(false);
      moveSnapshot = null;
      focus.main(); // the menu's button is off while the move is sent, so it cannot keep the focus
      if (snap === null || snap.board !== untracked(board)) return;
      void runMove(kind, undefined, snap.rows);
    },
    /** Reads the board's rows again (after "Refresh this board": it may bring no change event). */
    reread: () => void request(),
    /** Opens the "Move to…" menu. It saves the row IDs, their group, the board ID and the list
     * of targets: the choice sends exactly these rows, even if the highlight, the filters, the
     * board or the data changed behind the menu. */
    openMoveTo() {
      if (!canMoveTo()) return;
      const group = candidateGroup();
      const id = untracked(board);
      if (group === null || id === null) return;
      moveSnapshot = { rows: moveCandidates(), group, board: id, targets: moveTargets() };
      moveMenu.set(true);
    },
    /** Closes the "Move to…" menu and moves the keyboard focus to the main area. */
    closeMoveTo() {
      if (!untracked(moveMenu)) return;
      moveMenu.set(false);
      moveSnapshot = null;
      focus.main();
    },
    /** Moves the saved rows to another group. A choice for another board, or for a place that was
     * not a target when the menu opened, closes the menu and sends nothing. */
    moveToPlace: (place: string) => {
      const snap = moveSnapshot;
      moveMenu.set(false);
      moveSnapshot = null;
      focus.main();
      if (snap === null || snap.board !== untracked(board)) return;
      if (!snap.targets.some((target) => target.place === place)) return;
      void runMove("place", place, snap.rows);
    },
    /** Dismisses the thrown-error message of this board. Only this does: no read clears it. */
    dismissMoveError() {
      const id = untracked(board);
      if (id !== null) setMoveError(id, null);
      focus.main();
    },
    /** Checks a result's change again, by its local ID. A button gives its own result. For the action:
     * the first result on screen that can be checked. */
    resultCheck(result = untracked(readyResult)) {
      if (result?.localId != null) issues.changes()?.controls.check(result.localId);
    },
    /** The same for closing without checking: Rust's warning and a yes, never skipped. */
    resultClose(result = untracked(readyResult)) {
      if (result?.localId != null) issues.changes()?.controls.askClose(result.localId);
    },
    /** Dismisses a result and the message of its change (for the action: the first on screen). Only this and a
     * settled change remove an unclear result: no read does. */
    resultDismiss(one?: MoveAnswer) {
      if (one === undefined && untracked(moveError) !== null) return controls.dismissMoveError(); // it is above the results
      const result = one ?? untracked(results)[0];
      const id = untracked(board);
      if (id === null || result === undefined) return;
      if (result.localId != null) issues.changes()?.controls.dismiss(result.localId);
      setMoveResults(id, (kept) => kept.filter((one) => one !== result));
      focus.main();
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
    canMove,
    rankOff,
    byPerson,
    /** Whether moves are locked (a move is being sent, or waits for a newer read). */
    movesLocked: () => moving(),
    canMoveTo,
    /** The move results of this board, the newest first, until the person dismisses them. */
    results,
    resultReady,
    canResultCheck: () => readyResult() !== undefined,
    canResultClose: () => readyResult() !== undefined,
    canResultDismiss,
    /** The other groups of this board, for "Move to…". */
    moveTargets,
    moveMenu: moveMenu as () => boolean,
    /** The thrown-error message, until the person dismisses it. */
    moveError: moveError as () => string | null,
    dismissMoveError: () => controls.dismissMoveError(),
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
    display,
    /** The chosen columns that a row is wide enough for. */
    columns,
    /** The epic column shows only if there is room for the titles too, after the columns that a person chose. */
    epicsShown: computed(() => listWidth() - columnsWidth(columns()) >= LABELS_MIN_WIDTH),
    setListWidth: (width: number) => listWidth.set(width),
    /** The window carries a selection from another view: it is selected when the first read arrives, if Planning shows it. */
    preselect(issue: string) {
      if (untracked(read) === null) wanted = issue;
    },
    isActive: () => options.active(),
    revealSelected: () => void scroll.hooks.reveal(untracked(selectedId)),
  };
}

export type Planning = ReturnType<typeof createPlanning>;
