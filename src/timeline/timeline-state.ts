// The state of the project timeline (stories 5.1 to 5.3). Rust owns the rows, the dates, the ranges, the
// filters' rules, the blocker lines and every sentence (`Session.prepareTimeline`, `timelineFrame`,
// `timelineMove`, `timelineStep`, `timelineDetails`). This file keeps only what a person chose (the
// project, zoom, position as a date, closed rows, filters, the selected ID), the layout of the screen, and
// the order of the calls.
//
// The window has ONE session, and it lives in the Issues state (`issues.session`): this state only uses it,
// so a view switch opens no session and starts no sync.
//
// Scrolling. The rows are one `List` of row numbers (the keys are positions, `Frame.rows` has the issues),
// so names and bars always scroll up and down together. A scroll event costs one signal write (and a few
// comparisons): `ensureFrame` asks Rust for a new frame only when the viewport leaves the rows or the dates
// that the last frame covers, with a margin of ten rows and a lane width on each side.

import { batch, cleanup, computed, effect, signal, untracked } from "nsh";
import type { ViewRow, ChoiceList, FilterKind, Filters, MoveKind, SidebarItem, StepKind, TimelineDetails, TimelineFrame, TimelineQuery, TimelineRead, WireRow } from "jira";

import { changeTarget } from "../changes/target";
import { FILTER_FIELD, hasFilters, NO_FILTERS } from "../issues/choices";
import { createDetails } from "../issues/details-state";
import type { TimelineDates } from "../issues/details-host";
import { createShown } from "../issues/relations-state";
import type { Issues } from "../issues/issues-state";
import { createReader } from "../issues/read-loop";
import { createScrollHooks } from "../issues/scroll-hooks";
import { afterFrame, createScrollTrack } from "../issues/scroll-track";
import type { Context, Layer } from "../shortcuts/action";
import { DEFAULT_VIEW, loadSaved, DATES_MIN, NAME_MAX, NAME_MIN, NAME_STEP, NAME_W, parseZoom, saveClosed, saveFilters, saveProject, saveView, type ProjectChoices } from "./choices";
import { EDGE_ROWS, LINE_POINTS, OVERLAY_BELOW, PAD_ROWS, ROW_H } from "./sizes";

/** What the main area shows. */
export type TimelineMode = "loading" | "choose" | "empty" | "syncing" | "noMatches" | "error" | "failed" | "timeline";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));
const SAVE_MS = 400;
const MAX_TIMER_MS = 2 ** 31 - 1;

/** Makes the state. Call it in a component: its effects and timers end with it. `active` says whether the
 * timeline is on screen: while it is not, a change only marks the data as old. */
export function createTimeline(options: { issues: Issues; active: () => boolean }) {
  const { issues } = options;
  const project = signal<string | null>(null);
  const chosen = signal<Record<string, ProjectChoices>>({});
  const filterClosed = signal<Record<string, string[]>>({});
  const loaded = signal(false);
  const read = signal<TimelineRead | null>(null);
  const frame = signal<TimelineFrame | null>(null);
  const selectedId = signal<string | null>(null);
  const summary = signal<TimelineDetails | null>(null);
  const readError = signal<string | null>(null);
  const loading = signal(true);
  const offset = signal(0);
  const scrollY = signal(0);
  const body = signal({ width: 0, height: 0 });
  const rowCount = signal(0);
  const detailsOpen = signal(false);
  const groupWidth = signal(0);
  const filterOpen = signal(false);

  /** The timeline's own scroll tracking and hooks: the Issues list has its own, so they never disturb each other. */
  const scroll = { track: createScrollTrack(), hooks: createScrollHooks(), top: () => {}, to: (_y: number) => {} };
  const focus = { main: () => {}, details: () => {}, /** The window sets this: the action context that has the keyboard focus. */ context: (): Context => "timeline" };
  /** True while the keyboard focus is inside the details that open over the dates (they are inside the main pane). */
  const overlayFocused = signal(false);
  const session = () => issues.session();

  const defaults = (): ProjectChoices => ({ ...DEFAULT_VIEW, closed: [], filters: NO_FILTERS });
  const current = computed<ProjectChoices>(() => chosen()[project() ?? ""] ?? defaults());
  /** Only the width: a change of the date or the zoom must not make the lane look different. */
  const names = computed(() => current().names);
  /** The date lane is what the name column leaves of the scrolling area. */
  const laneWidth = computed(() => Math.max(0, body().width - names()));
  const overlay = computed(() => groupWidth() > 0 && groupWidth() < OVERLAY_BELOW);

  let dirty = false;
  let closed = false;
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let dayTimer: ReturnType<typeof setTimeout> | undefined;
  /** What the shown frame was asked for, to know when it is old. */
  let asked = { selected: null as string | null, blockers: false, noDates: false, zoom: "" };

  /** Shows a toast (the window's, through the Issues state). */
  const say = (text: string | null) => issues.say(text);

  // ---- what is chosen, and saved ---------------------------------------------------------------

  function update(patch: Partial<ProjectChoices>, persist: "view" | "closed" | "filters" | "none") {
    const id = untracked(project);
    if (id === null) return;
    const before = untracked(current);
    const same = (Object.keys(patch) as (keyof ProjectChoices)[]).every((key) => before[key] === patch[key]);
    if (same) return;
    const next = { ...before, ...patch };
    chosen.update((now) => ({ ...now, [id]: next }));
    if (persist === "view") scheduleSave();
    else if (persist === "closed") saveClosed(id, next.closed);
    else if (persist === "filters") saveFilters(id, next.filters);
  }
  /** A name width inside the limits: 200 to 800, and the date lane keeps 240 once the window has a width. */
  function setNames(width: number) {
    const room = untracked(body).width;
    const most = room > 0 ? Math.max(NAME_MIN, Math.min(NAME_MAX, room - DATES_MIN)) : NAME_MAX;
    update({ names: Math.round(Math.min(most, Math.max(NAME_MIN, width))) }, "view");
  }
  function scheduleSave() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(flushSave, SAVE_MS);
  }
  function flushSave() {
    clearTimeout(saveTimer);
    const id = untracked(project);
    if (id !== null) saveView(id, untracked(current));
  }

  // ---- reading ----------------------------------------------------------------------------------

  const query = (): TimelineQuery =>
    untracked(() => ({
      project: project() ?? "",
      closed: current().closed,
      filterClosed: filterClosed()[project() ?? ""] ?? [],
      filters: current().filters,
      selected: selectedId(),
    }));

  const rowsOf = (result: TimelineRead) => (untracked(current).noDates ? result.noDatesRows : result.totalRows);

  function apply(result: TimelineRead, ask: TimelineQuery) {
    batch(() => {
      read.set(result);
      readError.set(null);
      loading.set(false);
      rowCount.set(rowsOf(result));
      // Rust says which row to select. A selection the person made while Rust worked is kept.
      if (untracked(selectedId) === (ask.selected ?? null)) selectedId.set(result.selectedId ?? null);
    });
    clearTimeout(dayTimer);
    dayTimer = setTimeout(() => reader.request(), Math.min(MAX_TIMER_MS, Math.max(1000, result.dayEndsInMs + 500)));
    // The first time shows today. After that the saved date stays, kept inside the new range.
    move(untracked(current).position === null ? "start" : "clamp", 0, true);
    refreshSummary();
  }

  const reader = createReader<TimelineQuery, TimelineRead>({
    run: (ask) => {
      const open = session();
      return open === null ? Promise.reject(new Error("The saved issues are not open.")) : open.prepareTimeline(ask);
    },
    query,
    fresh: () => true,
    accept: async (result, ask, isCurrent) => {
      await scroll.hooks.preserveAnchor(() => apply(result, ask), isCurrent);
    },
    failed: (text) => {
      readError.set(text);
      loading.set(false);
    },
  });

  function request() {
    if (untracked(project) === null || session() === null) return;
    reader.request();
  }

  // ---- frames -----------------------------------------------------------------------------------

  function visibleRows(): { first: number; last: number } {
    const height = untracked(body).height;
    const first = Math.max(0, Math.floor(untracked(scrollY) / ROW_H));
    return { first, last: first + Math.max(1, Math.ceil(height / ROW_H)) };
  }

  /** Whether the shown frame still covers the viewport and was asked for the current choices. */
  function covers(shown: TimelineFrame | null): boolean {
    const result = untracked(read);
    if (shown === null || result === null || shown.stale || shown.prepared !== result.prepared) return false;
    const choices = untracked(current);
    if (asked.selected !== untracked(selectedId) || asked.blockers !== choices.blockers || asked.noDates !== choices.noDates || asked.zoom !== choices.zoom) return false;
    const { first, last } = visibleRows();
    const end = shown.firstRow + shown.rowCount;
    if (shown.firstRow > 0 && first < shown.firstRow + EDGE_ROWS) return false;
    if (end < shown.totalRows && last > end - EDGE_ROWS) return false;
    const x = untracked(offset);
    return x >= shown.coversFrom && x + untracked(laneWidth) <= shown.coversTo + 0.5;
  }

  /** Asks Rust for a frame, only if the viewport left what the last one covers (or `force`). */
  function ensureFrame(force = false) {
    const result = untracked(read);
    const open = session();
    if (result === null || open === null || untracked(laneWidth) <= 0) return;
    if (!force && covers(untracked(frame))) return;
    const choices = untracked(current);
    const { first, last } = visibleRows();
    const pad = untracked(laneWidth);
    const next = open.timelineFrame({
      prepared: result.prepared,
      zoom: choices.zoom,
      position: choices.position ?? 0,
      width: untracked(laneWidth),
      pad,
      firstRow: Math.max(0, first - PAD_ROWS),
      rowCount: last - first + 2 * PAD_ROWS,
      selected: untracked(selectedId),
      showAllBlockers: choices.blockers,
      noDatesOnly: choices.noDates,
    });
    if (next.stale) {
      request(); // the data is old (a new revision, or another day): prepare it again
      return;
    }
    asked = { selected: untracked(selectedId), blockers: choices.blockers, noDates: choices.noDates, zoom: choices.zoom };
    frame.set(next);
  }

  /** Moves the dates through Rust (it owns the date rules). `silent` is for a start or a clamp. */
  function move(kind: MoveKind, amount = 0, silent = false): boolean {
    const result = untracked(read);
    const open = session();
    if (result === null || open === null || untracked(laneWidth) <= 0) return false;
    const choices = untracked(current);
    const moved = open.timelineMove({
      prepared: result.prepared,
      kind,
      zoom: choices.zoom,
      position: choices.position ?? 0,
      width: untracked(laneWidth),
      selected: untracked(selectedId),
      amount,
    });
    if (moved.stale) {
      request();
      return false;
    }
    batch(() => {
      update({ zoom: parseZoom(moved.zoom), position: moved.position }, silent && kind === "clamp" ? "none" : "view");
      offset.set(moved.offset);
    });
    ensureFrame(true);
    return moved.moved;
  }

  // ---- the rows ---------------------------------------------------------------------------------

  const byRow = computed(() => {
    const map = new Map<number, WireRow>();
    for (const row of frame()?.rows ?? []) map.set(row.row, row);
    return map;
  });
  const numbers = computed(() => Array.from({ length: rowCount() }, (_, at) => at));

  /** Where an issue's row is among the rows that show now, or `null`. */
  function locate(id: string): number | null {
    const result = untracked(read);
    const open = session();
    if (result === null || open === null) return null;
    const found = open.timelineStep({ prepared: result.prepared, kind: "locate", selected: id, noDatesOnly: untracked(current).noDates });
    return found.stale ? null : (found.row ?? null);
  }

  /** Rust's words about the issue that the pane SHOWS (not the selected row: the two can differ). */
  function refreshSummary() {
    const result = untracked(read);
    const open = session();
    const id = untracked(shown.id);
    summary.set(result === null || open === null || id === null ? null : open.timelineDetails({ prepared: result.prepared, id }));
  }

  /** Scrolls the shortest way that shows row `at`. Fixed row heights make it exact. */
  function revealRow(at: number | null) {
    if (at === null) return;
    const viewport = untracked(body).height;
    const y = untracked(scrollY);
    const top = at * ROW_H;
    if (viewport <= 0) return;
    if (top < y) scroll.to(top);
    else if (top + ROW_H > y + viewport) scroll.to(top + ROW_H - viewport);
  }

  function select(id: string) {
    if (untracked(selectedId) === id) return;
    selectedId.set(id);
    refreshSummary();
    ensureFrame(true);
  }
  function selectAndShow(id: string, row: number | null) {
    select(id);
    revealRow(row ?? locate(id));
  }

  /** What `timelineStep` decided: select a row, open or close one. */
  function step(kind: StepKind) {
    const result = untracked(read);
    const open = session();
    if (result === null || open === null) return;
    const decided = open.timelineStep({ prepared: result.prepared, kind, selected: untracked(selectedId), noDatesOnly: untracked(current).noDates });
    if (decided.stale) {
      request();
      return;
    }
    if (decided.toggle !== null && decided.toggle !== undefined) setOpen(decided.toggle.id, decided.toggle.open);
    if (decided.select !== null && decided.select !== undefined) selectAndShow(decided.select, decided.row ?? null);
  }

  /** The IDs that count as closed now: while a filter is on, only the ones closed during it. */
  const closedIds = (): string[] => (hasFilters(untracked(current).filters) ? (untracked(filterClosed)[untracked(project) ?? ""] ?? []) : untracked(current).closed);
  function setClosedIds(next: string[]) {
    const id = untracked(project);
    if (id === null) return;
    if (hasFilters(untracked(current).filters)) filterClosed.update((now) => ({ ...now, [id]: next }));
    else update({ closed: next }, "closed");
    request();
  }
  function setOpen(id: string, open: boolean) {
    const now = closedIds();
    setClosedIds(open ? now.filter((other) => other !== id) : now.includes(id) ? now : [...now, id]);
  }

  // ---- filters ----------------------------------------------------------------------------------

  function setFilters(next: Filters) {
    const id = untracked(project);
    if (id === null) return;
    update({ filters: next }, "filters");
    filterClosed.update((now) => ({ ...now, [id]: [] }));
    request();
  }

  const filterControls = {
    toggle(kind: FilterKind, id: string) {
      const now = untracked(current).filters;
      const field = FILTER_FIELD[kind];
      const list = now[field];
      setFilters({ ...now, [field]: list.includes(id) ? list.filter((other) => other !== id) : [...list, id] });
    },
    remove(kind: FilterKind, id: string) {
      const now = untracked(current).filters;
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
      const id = untracked(project);
      if (open === null || id === null) throw new Error("The saved issues are not open.");
      return open.readChoices({ view: `project:${id}`, kind, selected: untracked(current).filters[FILTER_FIELD[kind]], text });
    },
  };

  const layer = computed<Layer | null>(() => (filterOpen() ? { id: "list-menu", allow: ["list.filter.clear"] } : null));

  // ---- starting ---------------------------------------------------------------------------------

  /** Chooses a project. Its saved choices apply, and the rows are prepared for it. */
  function chooseProject(id: string) {
    if (untracked(project) === id) return;
    flushSave();
    batch(() => {
      project.set(id);
      read.set(null);
      frame.set(null);
      rowCount.set(0);
      summary.set(null);
      readError.set(null);
      loading.set(true);
      offset.set(0);
      scrollY.set(0);
    });
    saveProject(id);
    scroll.top();
    request();
  }

  async function start() {
    const saved = await loadSaved();
    if (closed) return;
    batch(() => {
      chosen.set(saved.projects);
      if (saved.project !== null) project.set(saved.project);
      loaded.set(true);
    });
  }
  void start();

  // The data is prepared when the timeline is on screen and the session is open, and again after a
  // change that came while it was not.
  effect(() => {
    const on = options.active();
    const ready = loaded() && session() !== null;
    if (!on || !ready) return;
    untracked(() => {
      if (project() === null) {
        const here = issues.view();
        if (here.startsWith("project:")) project.set(here.slice("project:".length));
      }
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

  // The lane's width, the name column and the saved zoom decide the frame: ask again when one changes.
  effect(() => {
    const width = laneWidth();
    if (width > 0) untracked(() => move(untracked(current).position === null ? "start" : "clamp", 0, true));
  });

  /** The pane is in use only while this view shows AND its pane is open: nothing else reads relationships, fetches details or adds a step. */
  const paneOn = () => options.active() && detailsOpen();
  /** The issue the pane shows and its history: the timeline's OWN, like the list's. An entry opened in the pane selects its row if the
   * timeline shows it. If not, only the pane changes (Rust's `outsideText` says so): no closed row is opened and no trial
   * `prepareTimeline` is made, because that would replace the prepared data. */
  const shown = createShown({
    session: () => session(),
    selected: () => selectedId(),
    revision: () => read()?.revision ?? 0,
    showInList: (id) => {
      if (locate(id) === null) return Promise.resolve(false);
      selectAndShow(id, null);
      return Promise.resolve(true);
    },
    focusDetails: () => focus.details(),
    enabled: paneOn,
  });
  const details = createDetails({
    session: () => session(),
    target: shown.id,
    revision: () => read()?.revision ?? 0,
    enabled: paneOn,
  });
  // Rust's words follow the shown issue, and the prepared data.
  effect(() => {
    shown.id();
    read();
    untracked(refreshSummary);
  });
  /** True while the details or the relationships have the keyboard focus: "Open in Jira", "Copy issue key" and Cmd+R then act on the
   * shown issue. This includes the details that open over the dates. */
  const inDetails = () => focus.context() === "details" || focus.context() === "relations" || (untracked(overlay) && overlayFocused());
  const targetId = (of?: "shown"): string | null => (of === "shown" || inDetails() ? shown.id() : selectedId());
  /** The key of an issue: the row's, or what Rust said about it if it is not in the timeline. */
  function keyOf(id: string | null): string | null {
    if (id === null) return null;
    read();
    const result = untracked(read);
    const open = session();
    const found = result === null || open === null ? null : open.timelineDetails({ prepared: result.prepared, id });
    if (found !== null && found !== undefined) return found.row.key;
    return shown.id() === id ? (shown.relations()?.subject.openKey ?? shown.provisional()?.openKey ?? null) : null;
  }
  const targetKey = (of?: "shown") => keyOf(targetId(of));
  /** Cmd+R's refresh part for the issue this view acts on. */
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
    flushSave();
    clearTimeout(dayTimer);
  });

  // ---- what the screen shows --------------------------------------------------------------------

  const projects = computed<readonly SidebarItem[]>(() => issues.read()?.projects ?? []);
  const mode = computed<TimelineMode>(() => {
    // Nothing is saved at all: the first sync is running, or a problem is in the way.
    const saved = issues.read();
    if (saved !== null && !saved.hasSaved) {
      if (issues.status()?.busy === true) return "syncing";
      if (issues.attention() !== null) return "error";
    }
    if (project() === null) return loaded() ? "choose" : "loading";
    const now = read();
    if (now === null) return readError() !== null ? "failed" : loading() ? "loading" : "failed";
    if (!now.found) return "choose";
    const empty = now.empty;
    if (empty !== null && empty !== undefined) return empty.kind === "noMatches" ? "noMatches" : "empty";
    return "timeline";
  });

  /** The dates for the SHOWN issue only. If the words are for another issue, there are none: one issue's dates are never shown under another. */
  const dates = computed<TimelineDates | null>(() => {
    const now = summary();
    const id = shown.id();
    return now === null || id === null || now.row.id !== id ? null : { dates: now.dates, warnings: now.warnings, conflicts: now.conflicts };
  });

  const controls = {
    /** One shared function opens a key in Jira and one copies it (`issues.act`); this view gives its own target. */
    openInJira: (of?: "shown") => issues.act.openKey(untracked(() => targetKey(of))),
    copyKey: (of?: "shown") => issues.act.copyText(untracked(() => targetKey(of))),
    copyLink: (of?: "shown") => issues.act.copyLink(untracked(() => targetKey(of))),
    openPull: (of?: "shown") => issues.act.openPull(untracked(() => targetId(of)), untracked(() => targetKey(of))),
    /** Next (1) or previous (-1) row. Rust decides, from the rows that show now. */
    move(by: 1 | -1) {
      step(by === 1 ? "next" : "previous");
    },
    toggle: () => step("toggle"),
    right: () => step("right"),
    left: () => step("left"),
    openAll() {
      setClosedIds([]);
    },
    closeAll() {
      setClosedIds(untracked(read)?.closeable.slice() ?? []);
    },
    panEarlier: () => void move("pan", -1),
    panLater: () => void move("pan", 1),
    zoomIn: () => void move("zoomIn"),
    zoomOut: () => void move("zoomOut"),
    today: () => void move("today"),
    toSelected() {
      if (!move("toSelected")) say("The selected issue has no dates to go to.");
    },
    toggleBlockers() {
      update({ blockers: !untracked(current).blockers }, "view");
      ensureFrame(true);
    },
    toggleNoDates() {
      const next = !untracked(current).noDates;
      update({ noDates: next }, "view");
      const result = untracked(read);
      batch(() => {
        if (result !== null) rowCount.set(next ? result.noDatesRows : result.totalRows);
      });
      scroll.top();
      ensureFrame(true);
    },
    nameWider: () => setNames(untracked(current).names + NAME_STEP),
    nameNarrower: () => setNames(untracked(current).names - NAME_STEP),
    /** A drag of the edge between the names and the dates gave this width. */
    setNames,
    /** Puts the name column back to its first width. */
    resetNames: () => setNames(NAME_W),
    /** Enter: the details open (beside the dates, or over them in a small window), and take the focus. */
    openDetails() {
      const id = untracked(selectedId);
      if (id === null) return;
      detailsOpen.set(true);
      shown.fromSelection(id);
      shown.record(); // opened on purpose: a step of the history at once
      void afterFrame().then(() => focus.details());
    },
    /** Esc in the details: they close, and the focus goes back to the rows. */
    closeDetails() {
      shown.leave();
      overlayFocused.set(false);
      detailsOpen.set(false);
      focus.main();
    },
    /** The keyboard focus came into or left the details that open over the dates. */
    setOverlayFocus: (inside: boolean) => overlayFocused.set(inside),
    openFilter: filterControls.openFilter,
    clearFilters: filterControls.clear,
    reload() {
      request();
    },
    chooseProject,
    showMain() {
      focus.main();
    },
    /** The window came back to the timeline: use the project of the Issues view when it shows one. */
    activate() {
      const here = untracked(issues.view);
      if (here.startsWith("project:")) chooseProject(here.slice("project:".length));
      else if (untracked(project) !== null && untracked(read) !== null) request();
    },
  };

  return {
    controls,
    filter: {
      controls: filterControls,
      filterOpen: filterOpen as () => boolean,
      active: () => hasFilters(current().filters),
      filters: () => current().filters,
      layer,
    },
    filterInfo: () => read()?.filters,
    project: project as () => string | null,
    projects,
    read: read as () => TimelineRead | null,
    frame: frame as () => TimelineFrame | null,
    mode,
    settings: current,
    selectedId: selectedId as () => string | null,
    selectedRow: () => null as ViewRow | null,
    dates,
    details,
    shown,
    rowOf: (id: string): ViewRow | null => (summary()?.row.id === id ? summary()!.row : null),
    /** Whether the timeline's rows show the issue. It follows the prepared data and the choices. */
    inRows: (id: string) => {
      read();
      current();
      return locate(id) !== null;
    },
    hasShownKey: () => targetKey("shown") !== null,
    hasTarget: () => targetKey() !== null,
    /** The issue the change screens act on, like "Open in Jira": saved, with a key (stories 8.1 to 8.3). */
    target: (of?: "shown") => changeTarget(targetId(of), targetKey(of), shown),
    /** The window's change screens: the pane draws the changes of its shown issue from them. */
    changes: issues.changes,
    /** The pane is open over the dates and its relationships have the focus: the main context is `relations`. */
    overlayRelations: () => overlay() && detailsOpen() && shown.focused(),
    refreshTarget,
    act: issues.act,
    focus,
    scroll,
    readError: readError as () => string | null,
    offset: offset as () => number,
    laneWidth: laneWidth as () => number,
    rowNumbers: numbers,
    rowAt: (at: number) => byRow().get(at),
    rowCount: rowCount as () => number,
    detailsOpen: detailsOpen as () => boolean,
    overlay,
    detailsPane: computed(() => detailsOpen() && !overlay()),
    /** The window's panes together are this wide: below 1100 the details open over the dates. */
    setGroupWidth: (width: number) => groupWidth.set(width),
    /** The scrolling area has this size. The date lane is what the name column leaves. */
    setBody(width: number, height: number) {
      body.set({ width, height });
      ensureFrame();
    },
    /** The List's own offset: one write, and a frame only if the viewport left the covered rows. */
    onScrollY(y: number) {
      if (y === untracked(scrollY)) return;
      scrollY.set(y);
      ensureFrame();
    },
    scrollY: scrollY as () => number,
    /** Horizontal scrolling by points (a trackpad swipe or Shift and the wheel). Rust keeps it inside the range. */
    panBy(dx: number, lines = false) {
      if (dx !== 0) move("points", lines ? dx * LINE_POINTS : dx);
    },
    select,
    /** Selects the row that holds issue `id` and shows it, when the timeline has it. */
    selectIfShown(id: string): boolean {
      if (untracked(read) === null || locate(id) === null) return false;
      selectAndShow(id, null);
      return true;
    },
    /** The window carries a selection to the timeline before its first rows are read. Rust picks a row if it is not one. */
    preselect(id: string) {
      if (untracked(read) === null) selectedId.set(id);
    },
    toggleByArrow(id: string) {
      select(id);
      focus.main();
      step("toggle");
    },
    /** Where an issue's row is. */
    locate,
    hasIssue: () => selectedId() !== null,
    canToggle: () => selectedId() !== null,
    hasFilters: () => hasFilters(current().filters),
    hasNoDatesRows: () => (read()?.noDatesRows ?? 0) > 0,
    canRefresh: () => targetId() !== null,
    ensureFrame,
    flushSave,
    zoomName: computed(() => current().zoom),
    request,
  };
}

/** The state of the timeline. */
export type Timeline = ReturnType<typeof createTimeline>;
