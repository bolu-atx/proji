// The state of the issue list. Rust owns the saved issues and every rule about them: it returns
// rows that are ready to draw (`Session.readView`). This file owns only what a person chose: the
// view, the layout, the closed rows, the selected ID, and the order of the calls.
//
// Selection moves with the rows TSX already has, so j and k never wait for Rust. Everything that
// needs data (a view, a layout, a closed row) asks for a new read. One read runs at a time, and the
// old rows stay on screen until the new ones arrive (`read-loop.ts`).
import { batch, cleanup, Clipboard, computed, openUrl, signal, untracked } from "nsh";

import { Find, Views } from "jira";
import type { ChangeEvent, ChoiceList, ChoicesQuery, DetailsRequest, FrameRequest, GroupBy, Layout, MoveRequest, Moved, RequestUse, StartResult, StepRequest, StepResult, SyncStatus, TimelineDetails, TimelineFrame, TimelineQuery, TimelineRead, ViewQuery, ViewRead, ViewRow } from "jira";

import type { BoardsSession } from "../boards/session";
import type { Changes } from "../changes/changes-state";
import { changeTarget } from "../changes/target";
import { createToasts, type ToastOptions } from "../toasts/toast-state";
import type { ChangesSession } from "../changes/session";
import type { Context } from "../shortcuts/action";
import type { FindSession } from "../find/find-state";
import type { MapSession } from "../map/map-state";
import type { SettingsSession } from "../settings/controls";
import { DEFAULT_GROUP, DEFAULT_LAYOUT, DEFAULT_VIEW, filtersText, hasFilters, loadChoices, NO_FILTERS, saveClosed, saveGroup, saveLayout, saveView } from "./choices";
import { createDisplay } from "../fields/display-state";
import { DEFAULT_SHOWN, fitting, saveShown, type Shown } from "../fields/fields";
import { createDetails, type DetailsSession } from "./details-state";
import { safeUrl } from "../ui/safe-link";
import { createListFilter } from "./list-filter-state";
import { createShown, type RelationsSession } from "./relations-state";
import { createReader } from "./read-loop";
import { createScrollHooks } from "./scroll-hooks";
import { createScrollTrack } from "./scroll-track";
import { LABELS_MIN_WIDTH } from "./sizes";

/** What the list needs from a `Session`. A stand-in in a test has the same members. */
export interface SessionLike extends DetailsSession, RelationsSession, BoardsSession, FindSession, SettingsSession, ChangesSession, MapSession {
  onChange(listener: (value: ChangeEvent) => void): () => void;
  onStatus(listener: (value: SyncStatus) => void): () => void;
  status(): Promise<SyncStatus>;
  /** How many requests proji made, and how near Jira's rate limit is (story 6.5). From memory, at once. It sends nothing. */
  requestUse(): RequestUse;
  readView(query: ViewQuery): Promise<ViewRead>;
  /** The values of one filter type, from the saved issues of the view (story 4.3). */
  readChoices(query: ChoicesQuery): Promise<ChoiceList>;
  startSyncing(): Promise<StartResult>;
  startSync(): Promise<StartResult>;
  close(): Promise<void>;
  /** The project timeline (stories 5.1 to 5.3). `prepareTimeline` is the slow call, off the engine thread.
   * The others answer from memory at once, so they are not promises (docs/architecture.md). */
  prepareTimeline(query: TimelineQuery): Promise<TimelineRead>;
  timelineFrame(request: FrameRequest): TimelineFrame;
  timelineMove(request: MoveRequest): Moved;
  timelineStep(request: StepRequest): StepResult;
  timelineDetails(request: DetailsRequest): TimelineDetails | null;
}

/** What the main area shows. */
export type Mode = "loading" | "list" | "setup" | "syncing" | "error" | "empty" | "failed";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Makes the state and starts the session. Call it in a component: the session closes with it.
 * It calls `startSyncing()` once for the session: Rust runs the launch sync and then the schedule. */
export function createIssues(options: { open: () => Promise<SessionLike>; active?: () => boolean }) {
  const read = signal<ViewRead | null>(null);
  const view = signal(DEFAULT_VIEW);
  const layouts = signal<Record<string, Layout>>({});
  const groups = signal<Record<string, GroupBy>>({});
  const closedByView = signal<Record<string, string[]>>({});
  const selectedId = signal<string | null>(null);
  const status = signal<SyncStatus | null>(null);
  const readError = signal<string | null>(null);
  const loading = signal(true);
  /** The window's toasts (story 8.11): every view says what happened through them. */
  const toasts = createToasts();
  const width = signal(0);
  /** What the sidebar's live region says. It changes only when the kind of state changes. */
  const announcement = signal("");
  /** The window's change screens (stories 8.1 to 8.3), set once by the window. Every view's details pane draws the changes of its shown issue from it. */
  const changesSlot = signal<Changes | null>(null);

  /** The list's own scroll tracking and hooks: a second view has its own, so they never disturb each other. */
  const scroll = { track: createScrollTrack(), hooks: createScrollHooks() };
  const { preserveAnchor, reveal } = scroll.hooks;
  /** The window's one session. It is a signal so that the other views start when it opens. */
  const sessionSignal = signal<SessionLike | null>(null);
  /** Listeners of the other views: Rust keeps ONE change listener per session, so the list fans it out. */
  const changeListeners = new Set<(value: ChangeEvent) => void>();
  let session: SessionLike | null = null;
  let closed = false;
  let scrollToSelection = false;
  /** The window sets this: it moves the keyboard focus to the list. */
  const focus = { main: () => {}, details: () => {}, /** The window sets this: the action context that has the keyboard focus. */ context: (): Context => "list" };

  let dayTimer: ReturnType<typeof setTimeout> | undefined;
  const rows = computed<readonly ViewRow[]>(() => read()?.rows ?? []);
  const index = computed(() => {
    const map = new Map<string, number>();
    rows().forEach((row, at) => map.set(row.id, at));
    return map;
  });
  const wantedLayout = computed(() => layouts()[view()] ?? DEFAULT_LAYOUT);
  const wantedGroup = computed<GroupBy>(() => groups()[view()] ?? DEFAULT_GROUP);
  /** The layout of the rows on screen. It follows a change when the new rows arrive. */
  const layout = computed<Layout>(() => read()?.layout ?? wantedLayout());
  const selectedRow = computed<ViewRow | null>(() => {
    const id = selectedId();
    const at = id === null ? undefined : index().get(id);
    return at === undefined ? null : (rows()[at] ?? null);
  });
  const selectedIssueId = computed<string | null>(() => {
    const row = selectedRow();
    return row !== null && row.kind === "issue" ? row.issueId : null;
  });
  /** The row that shows an issue, or `null`: the selected row if it is one of them, else the first. An issue grouped by label has several rows. */
  const rowOf = (issue: string): ViewRow | null => {
    const selected = selectedRow();
    if (selected !== null && selected.issueId === issue) return selected;
    return rows().find((row) => row.issueId === issue) ?? null;
  };
  /** The issue the details pane shows and its relationships (story 4.2). It follows the selection, but an entry
   * opened in the pane can show an issue that the list does not (`relations-state.ts`). */
  const shown = createShown({
    session: () => session,
    selected: selectedIssueId,
    revision: () => read()?.revision ?? 0,
    showInList,
    focusDetails: () => focus.details(),
    enabled: options.active,
  });
  /** The details pane (story 4.1): the shown issue's saved and fresh details, from Rust. */
  const details = createDetails({
    session: () => session,
    target: shown.id,
    revision: () => read()?.revision ?? 0,
    enabled: options.active,
  });
  /** True while the details pane (or its relationships) has the keyboard focus. */
  const inDetails = () => focus.context() === "details" || focus.context() === "relations";
  /** The issue that "Cmd+R", "Open in Jira" and "Copy issue key" act on: the shown issue when the details have the focus, the selected row when
   * the list does. */
  const targetId = (of?: "shown"): string | null => (of === "shown" || inDetails() ? shown.id() : selectedIssueId());
  const targetKey = (of?: "shown"): string | null => {
    const id = targetId(of);
    if (id === null) return null;
    const row = rowOf(id);
    if (row !== null) return row.key;
    return shown.id() === id ? (shown.relations()?.subject.openKey ?? shown.provisional()?.openKey ?? null) : null;
  };
  const attention = computed(() => read()?.attention ?? null);
  const needsSetup = computed(() => attention()?.setup === true);
  const mode = computed<Mode>(() => {
    const now = read();
    if (now === null) return loading() ? "loading" : "failed";
    if (now.rows.length > 0) return "list";
    if (now.hasSaved) return "empty"; // other views have issues: a problem is only a banner
    if (now.attention?.setup === true) return "setup";
    if (status()?.busy === true) return "syncing"; // a first sync is always full, so it is busy
    if (now.attention !== undefined && now.attention !== null) return "error";
    return "empty";
  });

  const query = (): ViewQuery =>
    untracked(() => {
      const id = selectedId();
      return {
        view: view(),
        layout: wantedLayout(),
        group: wantedGroup(),
        closed: closedByView()[view()] ?? [],
        sort: listFilter.sort().key,
        reverse: listFilter.sort().reverse,
        filters: listFilter.filters(),
        filterClosed: listFilter.filterClosed(),
        selected: id,
        selectedIndex: id === null ? null : (index().get(id) ?? null),
      };
    });

  /** Shows a result: the rows, and the selection if the selected row is gone. */
  function apply(result: ViewRead, asked: ViewQuery) {
    batch(() => {
      // Rust says that a view does not exist: it read My Issues.
      if (result.view !== asked.view) {
        view.set(result.view);
        saveView(result.view);
      }
      read.set(result);
      // Grouped by due date, the groups can change when the day ends: Rust says when, and the list reads again then.
      clearTimeout(dayTimer);
      if (result.dayEndsInMs !== null && result.dayEndsInMs !== undefined) dayTimer = setTimeout(() => reader.request(), result.dayEndsInMs);
      readError.set(null);
      loading.set(false);
      const current = untracked(selectedId);
      if (current === null || !untracked(() => index().has(current))) selectedId.set(result.selectedId ?? null);
    });
  }

  const reader = createReader<ViewQuery, ViewRead>({
    run: (asked) => (session === null ? Promise.reject(new Error("The saved issues are not open.")) : session.readView(asked)),
    query,
    fresh: (result) => {
      const now = untracked(read);
      return !(now !== null && now.view === result.view && result.revision < now.revision);
    },
    accept: async (result, asked, current) => {
      await preserveAnchor(() => apply(result, asked), current);
      if (scrollToSelection && current()) {
        scrollToSelection = false;
        void reveal(untracked(selectedId));
      }
    },
    failed: (text) => {
      readError.set(text);
      loading.set(false);
    },
  });

  // The sort and the filters of each view, and the menus that change them.
  const listFilter = createListFilter({
    view,
    session: () => session,
    reload: () => reader.request(),
    wantScroll: () => {
      scrollToSelection = true;
    },
    focusList: () => focus.main(),
  });

  // The fields that each view shows (story 7.4), and the menu that changes them.
  const fields = signal<Record<string, Shown>>({});
  /** The saved choices are applied: before that, a choice would replace a saved one. */
  const fieldsRead = signal(false);
  const display = createDisplay({
    shown: () => fields()[view()] ?? DEFAULT_SHOWN.issues,
    keep: (next) => {
      const here = untracked(view);
      fields.update((all) => ({ ...all, [here]: next }));
      saveShown("issues", here, next);
    },
    ready: () => fieldsRead(),
    focusList: () => focus.main(),
  });

  /** Shows a toast. `null` says nothing (a result that needs no message). */
  function say(text: string | null, options?: ToastOptions) {
    if (text !== null) toasts.show(text, options);
  }

  /** The kind of state that a screen reader hears about. Progress, the clock and a quiet delta are not one. */
  const kindOf = (next: SyncStatus) =>
    next.busy ? "busy" : next.queued ? "queued" : next.paused ? "paused" : next.lastFailure ? `failed ${next.lastFailure.at}` : "idle";
  let announcedKind: string | null = null;

  /** Keeps the status. The announcement is Rust's `sidebarText` at the moment the kind changed. */
  function keep(next: SyncStatus) {
    status.set(next);
    const kind = kindOf(next);
    if (kind === announcedKind) return;
    announcedKind = kind;
    announcement.set(next.sidebarText);
  }

  function onStatus(next: SyncStatus) {
    const before = untracked(status);
    keep(next);
    // A quiet delta changes none of these. A committed change comes through `onChange`. The end of a
    // full or manual sync, a new or cleared failure and a pause change `attention`: read again.
    const failed = (value: SyncStatus) => value.lastFailure !== null && value.lastFailure !== undefined;
    if (before === null || before.busy !== next.busy || failed(before) !== failed(next) || before.paused !== next.paused) {
      reader.request();
    }
  }

  const stops: (() => void)[] = [];
  async function start() {
    const saved = loadChoices(); // never rejects
    let opened: SessionLike;
    try {
      opened = await options.open();
    } catch (error) {
      readError.set(message(error));
      loading.set(false);
      return;
    }
    if (closed) {
      void opened.close().catch(() => {});
      return;
    }
    session = opened;
    sessionSignal.set(opened);
    const choices = await saved;
    if (closed) return;
    batch(() => {
      view.set(choices.view);
      layouts.set(choices.layouts);
      groups.set(choices.groups);
      closedByView.set(choices.closed);
      listFilter.load({ sorts: choices.sorts, filters: choices.filters });
      fields.set(choices.fields);
      fieldsRead.set(true);
    });
    // Listen before the first read, so that no change is missed.
    stops.push(
      opened.onChange((value) => {
        reader.request();
        changeListeners.forEach((listener) => listener(value));
      }),
    );
    stops.push(opened.onStatus(onStatus));
    reader.request();
    try {
      const first = await opened.status();
      if (closed) return;
      keep(first);
      // A store that could not open has nothing to sync. Saved issues show without the network.
      if (first.state !== "closed") {
        const started = await opened.startSyncing();
        if (closed) return;
        keep(started.status);
        const problem = started.outcome === "failed" ? started.problem : null;
        if (problem !== null && problem !== undefined) say(`${problem.title}. ${problem.fix}`);
      }
    } catch (error) {
      if (!closed) say(message(error));
    }
  }

  cleanup(() => {
    closed = true;
    reader.close();
    stops.splice(0).forEach((stop) => stop());
    // THE ORDER: the comment draft is saved first, by the change screens that hold it, and the session closes after
    // it. A cleanup's promise is not awaited by NSH (`cleanup` takes `() => void`), so this only orders the two calls.
    // The quit listener in `issues-app.tsx` does the same with a time limit: NSH runs every quit listener at once, so
    // this must not close the session there too.
    clearTimeout(dayTimer);
    const draft = untracked(changesSlot)?.flush() ?? Promise.resolve(true);
    void draft.catch(() => true).then(() => session?.close().catch(() => {}));
  });
  void start();

  // While a filter is on, Rust ignores the saved closed rows and shows every match. A row that a
  // person closes then goes to `filterClosed`, which is never saved: clearing the filter brings back
  // the saved closed rows as they were.
  const ids = (): string[] => (listFilter.active() ? listFilter.filterClosed() : (closedByView()[view()] ?? []));
  function setClosed(next: string[]) {
    if (untracked(listFilter.active)) {
      listFilter.controls.setFilterClosed(next);
      return;
    }
    const name = untracked(view);
    closedByView.update((now) => ({ ...now, [name]: next }));
    saveClosed(name, next);
    reader.request();
  }
  const isClosed = (id: string) => untracked(ids).includes(id);

  function select(id: string) {
    selectedId.set(id);
    // A press on the selected row shows it again, also when the pane shows an issue that is not in the list.
    const at = untracked(index).get(id);
    const row = at === undefined ? undefined : untracked(rows)[at];
    shown.fromSelection(row?.kind === "issue" ? row.issueId : null);
  }
  function selectAndShow(id: string) {
    select(id);
    void reveal(id);
  }

  /** The pane opened issue `id`. If the rows show it, select it. If it is under closed rows (`ancestors` are the
   * parents above it) and opening them makes it show, open them as a person would (saved, or the
   * filter's temporary rows while a filter is on). Never changes a filter. Gives false, and changes nothing, if the
   * view cannot show it. */
  async function showInList(id: string, ancestors: readonly string[]): Promise<boolean> {
    const here = untracked(() => rowOf(id));
    if (here !== null) {
      selectAndShow(here.id);
      return true;
    }
    const open = session;
    const now = untracked(ids);
    if (open === null || !now.some((one) => ancestors.includes(one))) return false;
    const next = now.filter((one) => !ancestors.includes(one));
    const start = snapshot();
    const trial: ViewQuery = { ...query(), selected: id, selectedIndex: null, ...(untracked(listFilter.active) ? { filterClosed: next } : { closed: next }) };
    try {
      const result = await open.readView(trial);
      // The person changed the view, its filters or the selection meanwhile: this answer is for the old one.
      if (closed || snapshot() !== start || !result.rows.some((row) => row.issueId === id)) return false;
    } catch {
      return false;
    }
    scrollToSelection = true;
    select(id);
    setClosed(next);
    return true;
  }

  /** What shows the list now, as one text: a late answer of `reveal` is dropped if it changed. */
  const snapshot = () =>
    untracked(() => `${view()}|${layouts()[view()] ?? DEFAULT_LAYOUT}|${wantedGroup()}|${filtersText(listFilter.filters())}|${listFilter.filterClosed().join(",")}|${selectedId()}`);
  let reveals = 0; // counts the calls of `showFound`
  /** Shows a found issue IN THE TREE (story 6.1): opens its closed parents (saved ones, or the filter's temporary ones while a
   * filter is on, as `showInList` does). If this view cannot show it, All Issues does, in the tree. If that view's filters hide it,
   * only that view's filters are cleared. Nothing changes until a read of Rust's proves that the row shows (`trial`). It says
   * exactly what changed (Rust's `Find.revealText`). If no list can show it, only the details pane opens it, and the pane says so.
   * `hooks.wanted` is false once the person did something else: the answer then changes nothing. `hooks.enter` goes to this
   * view (from the timeline) right before the change. */
  async function showFound(id: string, key: string, hooks: { wanted: () => boolean; enter: () => void }): Promise<void> {
    const open = session;
    if (open === null) return;
    const mine = ++reveals;
    const start = snapshot();
    let ancestors: readonly string[] = [];
    try {
      ancestors = (await open.readRelations(id)).relations?.ancestorIds ?? [];
    } catch {
      // The parents are not known: it is tried without opening any.
    }
    const live = () => !closed && mine === reveals && hooks.wanted() && snapshot() === start;
    const here = { view: untracked(view), layout: untracked(wantedLayout) };
    const plans = [
      { view: here.view, layout: here.layout, clear: false },
      { view: "all", layout: "tree" as Layout, clear: false },
      { view: "all", layout: "tree" as Layout, clear: true },
    ].filter((plan, at, all) => all.findIndex((one) => one.view === plan.view && one.layout === plan.layout && one.clear === plan.clear) === at);
    for (const plan of plans) {
      if (!live()) return;
      const own = listFilter.of(plan.view);
      const filters = plan.clear ? NO_FILTERS : own.filters;
      const filtered = hasFilters(filters);
      const saved = untracked(closedByView)[plan.view] ?? [];
      // The temporary rows of a filter exist only for the view that shows.
      const list = filtered ? (plan.view === here.view ? untracked(listFilter.filterClosed) : []) : saved;
      const next = list.filter((one) => !ancestors.includes(one));
      const trial: ViewQuery = {
        view: plan.view,
        layout: plan.layout,
        group: untracked(groups)[plan.view] ?? DEFAULT_GROUP,
        closed: filtered ? saved : next,
        sort: own.sort.key,
        reverse: own.sort.reverse,
        filters,
        filterClosed: filtered ? next : [],
        selected: id,
        selectedIndex: null,
      };
      let shows = false;
      try {
        const result = await open.readView(trial);
        shows = result.view === plan.view && result.rows.some((row) => row.issueId === id);
      } catch {
        shows = false;
      }
      if (!live()) return;
      if (!shows) continue;
      const before = untracked(layouts)[plan.view] ?? DEFAULT_LAYOUT;
      hooks.enter();
      batch(() => {
        if (plan.view !== here.view) {
          listFilter.controls.leaveView(here.view);
          view.set(plan.view);
          saveView(plan.view);
        }
        if (plan.layout !== before) {
          layouts.update((now) => ({ ...now, [plan.view]: plan.layout }));
          saveLayout(plan.view, plan.layout);
        }
      });
      if (plan.clear && hasFilters(own.filters)) listFilter.controls.clear();
      if (next.length < list.length) {
        if (filtered) listFilter.controls.setFilterClosed(next);
        else {
          closedByView.update((now) => ({ ...now, [plan.view]: next }));
          saveClosed(plan.view, next);
        }
      }
      scrollToSelection = true;
      selectedId.set(id);
      shown.fromSelection(id);
      shown.record(); // one step of the history
      reader.request();
      const text = Find.revealText({
        key,
        wentTo: plan.view === here.view ? null : "All Issues",
        treeLayout: plan.layout === "tree" && before !== "tree",
        parentsOpened: list.length - next.length,
        filtersCleared: plan.clear && hasFilters(own.filters),
      });
      if (text !== null && text !== undefined) say(text);
      return;
    }
    if (!live()) return;
    hooks.enter();
    void shown.open(id);
    say(Find.paneOnlyText(key));
  }

  /** Whether a sync can start now: see `canSync` in the result. */
  const canSync = () => {
    const now = status();
    return now !== null && now.state !== "closed" && !(now.state === "running" && now.kind === "full") && !now.queued;
  };

  /** Opens an issue in Jira and copies a key: ONE function each for every view. A view gives the key of its own target. Both say
   * what happened in a toast (Rust's sentence). */
  const actions = {
    async openKey(key: string | null) {
      if (key === null) return;
      let url: string;
      try {
        url = await Views.issueUrl(key);
      } catch (error) {
        say(message(error)); // Rust's sentence
        return;
      }
      let opened = false;
      try {
        opened = (await openUrl(url)).opened;
      } catch {
        opened = false;
      }
      say(Views.resultText("openInJira", key, opened));
    },
    async copyText(key: string | null) {
      if (key === null) return;
      let copied = false;
      try {
        copied = (await Clipboard.writeText(key)) !== "failed";
      } catch {
        copied = false;
      }
      say(Views.resultText("copyKey", key, copied));
    },
    /** Opens the first pull request of an issue. Rust orders them: open and draft first, then the newest. The saved details
     * hold them, so an issue whose details were never read has none: the toast says so. */
    async openPull(id: string | null, key: string | null) {
      if (id === null || key === null) return;
      let url: string | null = null;
      try {
        url = (await session?.readDetails(id))?.details?.pullRequests[0]?.url ?? null;
      } catch {
        url = null;
      }
      const safe = url === null ? null : safeUrl(url);
      if (safe === null) {
        say(Views.resultText("noPull", key, false));
        return;
      }
      let opened = false;
      try {
        opened = (await openUrl(safe)).opened;
      } catch {
        opened = false;
      }
      say(Views.resultText("openPull", key, opened));
    },
    async copyLink(key: string | null) {
      if (key === null) return;
      let url: string;
      try {
        url = await Views.issueUrl(key);
      } catch (error) {
        say(message(error)); // Rust's sentence
        return;
      }
      let copied = false;
      try {
        copied = (await Clipboard.writeText(url)) !== "failed";
      } catch {
        copied = false;
      }
      say(Views.resultText("copyLink", key, copied));
    },
  };

  /** The refresh part of Cmd+R for the issue this view acts on: the pane's refresh if the pane shows it, else a direct ask. */
  function refreshTarget() {
    const open = session;
    const id = untracked(targetId);
    if (open === null || id === null) return;
    if (id === untracked(shown.id)) details.refresh();
    else void open.refreshDetails(id, true).catch(() => {});
  }

  const controls = {
    /** Next (1) or previous (-1) row. It uses the rows on screen: no call to Rust. */
    move(step: 1 | -1) {
      const list = untracked(rows);
      if (list.length === 0) return;
      const id = untracked(selectedId);
      const at = id === null ? undefined : untracked(index).get(id);
      const next = at === undefined ? 0 : Math.min(list.length - 1, Math.max(0, at + step));
      if (next !== at) selectAndShow(list[next]!.id);
    },
    /** Opens a closed row or closes an open one. */
    toggle() {
      const row = untracked(selectedRow);
      if (row?.canOpen !== true) return;
      const now = untracked(ids);
      setClosed(isClosed(row.id) ? now.filter((id) => id !== row.id) : [...now, row.id]);
    },
    /** Opens the row, or goes to its first child. */
    right() {
      const row = untracked(selectedRow);
      if (row === null || !row.canOpen) return;
      if (isClosed(row.id)) setClosed(untracked(ids).filter((id) => id !== row.id));
      else if (row.firstChild !== null && row.firstChild !== undefined) selectAndShow(row.firstChild);
    },
    /** Closes the row, or goes to its parent. */
    left() {
      const row = untracked(selectedRow);
      if (row === null) return;
      if (row.canOpen && !isClosed(row.id)) setClosed([...untracked(ids), row.id]);
      else if (row.parentRow !== null && row.parentRow !== undefined) selectAndShow(row.parentRow);
    },
    openAll() {
      setClosed([]);
    },
    closeAll() {
      setClosed(untracked(read)?.closeable.slice() ?? []);
    },
    setLayout(next: Layout) {
      const name = untracked(view);
      if (untracked(wantedLayout) === next && untracked(layout) === next) return;
      layouts.update((now) => ({ ...now, [name]: next }));
      saveLayout(name, next);
      scrollToSelection = true;
      reader.request();
    },
    toggleLayout() {
      controls.setLayout(untracked(layout) === "tree" ? "status" : "tree");
    },
    /** Groups the list of this view by `next`, and shows the grouped list (story 7.5). */
    setGroup(next: GroupBy) {
      const name = untracked(view);
      if (untracked(wantedGroup) === next && untracked(layout) === "status") return;
      groups.update((now) => ({ ...now, [name]: next }));
      saveGroup(name, next);
      if (untracked(wantedLayout) !== "status") {
        layouts.update((now) => ({ ...now, [name]: "status" }));
        saveLayout(name, "status");
      }
      scrollToSelection = true;
      reader.request();
    },
    goTo(next: string) {
      focus.main();
      if (next === untracked(view)) return;
      listFilter.controls.leaveView(untracked(view));
      view.set(next);
      saveView(next);
      scrollToSelection = true;
      reader.request();
    },
    showList() {
      focus.main();
    },
    sortBy: listFilter.controls.sortBy,
    reverseSort: listFilter.controls.reverseSort,
    openFilter: listFilter.controls.openFilter,
    clearFilters: listFilter.controls.clear,
    /** Reads the saved issues again. */
    reload() {
      reader.request();
    },
    async syncNow(refresh: () => void = refreshTarget) {
      const open = session;
      if (open === null) return;
      // Cmd+R also refreshes the open issue, once, and does it when no sync can start (a full sync
      // runs or is queued). A sync starts only if `canSync`, so there is never a second one. The view
      // that shows gives the refresh of its own pane: there is one session and one sync for both views.
      refresh();
      if (!canSync()) return;
      try {
        const result = await open.startSync();
        if (closed) return;
        keep(result.status);
        // "started" and "queued" need no message: the sidebar says it (Rust's text). A refusal that
        // the status does not show, such as a sync in another process, is Rust's problem text.
        const shown = result.status.busy || result.status.queued;
        const problem = result.problem;
        say(problem === null || problem === undefined || (shown && result.outcome !== "failed") ? null : `${problem.title}. ${problem.fix}`);
      } catch (error) {
        say(message(error));
      }
    },
    /** Enter in the list: the keyboard focus goes to the details pane. */
    openDetails() {
      const id = untracked(selectedIssueId);
      if (id === null) return;
      shown.fromSelection(id);
      shown.record(); // opened on purpose: a step of the history at once
      focus.details();
    },
    /** Esc in the details pane: the keyboard focus goes back to the list. */
    closeDetails() {
      focus.main();
    },
    /** `of: "shown"`: the pane's own button, always for the shown issue. */
    openInJira: (of?: "shown") => actions.openKey(untracked(() => targetKey(of))),
    copyKey: (of?: "shown") => actions.copyText(untracked(() => targetKey(of))),
    copyLink: (of?: "shown") => actions.copyLink(untracked(() => targetKey(of))),
    openPull: (of?: "shown") => actions.openPull(untracked(() => targetId(of)), untracked(() => targetKey(of))),
  };

  return {
    controls,
    /** The sort and the filters, and the menus that change them. */
    filter: listFilter,
    /** The types, chips and words of the filters that are on (the menu and the chips read it). */
    filterInfo: () => read()?.filters,
    rows,
    layout,
    mode,
    attention,
    needsSetup,
    selectedId: selectedId as () => string | null,
    selectedRow,
    status: status as () => SyncStatus | null,
    read: read as () => ViewRead | null,
    view: view as () => string,
    readError: readError as () => string | null,
    /** The window's toasts, drawn once by the window. */
    toasts,
    display,
    /** The chosen columns that the list is wide enough for. */
    columns: computed(() => fitting(display.shown(), width())),
    /** Too narrow for the labels: every part of a row but the title takes only the room it needs. 0 is not measured yet. */
    tight: computed(() => width() > 0 && width() < LABELS_MIN_WIDTH),
    /** The place of a row among the rows on screen. */
    indexOf: (id: string) => untracked(index).get(id),
    select,
    /** The arrow of a row was pressed: opens or closes that row, and moves the focus to the list. */
    toggleByArrow(id: string) {
      select(id);
      focus.main();
      controls.toggle();
    },
    setWidth: (next: number) => width.set(next),
    focus,
    scroll,
    /** The window's session, once it is open. The other views use it: there is one session and one sync. */
    session: sessionSignal as () => SessionLike | null,
    /** Rust says the changes to Jira were updated (`onChanges`, once, in `changes-state.ts`): the list reads again and every other view hears it
     * like a committed change, so a view that is not on screen is only marked as old. */
    /** The change screens, or `null` before the window made them. The pane reads it; it is the same for every view. */
    changes: changesSlot as () => Changes | null,
    setChanges: (next: Changes) => changesSlot.set(next),
    notifyChanges(value: ChangeEvent) {
      reader.request();
      changeListeners.forEach((listener) => listener(value));
    },
    /** Calls `listener` after each committed change, like the list does. Gives back a function that removes it. */
    onChange(listener: (value: ChangeEvent) => void): () => void {
      changeListeners.add(listener);
      return () => changeListeners.delete(listener);
    },
    /** Opens a key in Jira and copies one: shared by every view. */
    act: actions,
    /** Shows a short sentence in a toast, with what it was about as its title. */
    say,
    /** The refresh of the issue this view acts on. */
    refreshTarget,
    /** The issue of the selected row, or `null` for a group. */
    selectedIssue: selectedIssueId,
    /** The selected row's ID, set by the window when the person comes back to this view with a selection. */
    selectIfShown(id: string): boolean {
      const row = untracked(() => rowOf(id));
      if (row === null) return false;
      selectAndShow(row.id);
      return true;
    },
    /** Whether the keys of a row can run: there is a selected row of that kind. */
    hasIssue: () => selectedIssueId() !== null,
    /** Whether "Open in Jira" and "Copy issue key" can run: the issue they act on has a key. */
    hasTarget: () => targetKey() !== null,
    /** The issue the change screens act on, like "Open in Jira": saved, with a key (stories 8.1 to 8.3). */
    target: (of?: "shown") => changeTarget(targetId(of), targetKey(of), shown),
    /** Whether the pane's own buttons can run: the shown issue has a key. */
    hasShownKey: () => targetKey("shown") !== null,
    /** Whether "Clear filters" can run: a filter is on. */
    hasFilters: () => listFilter.active(),
    canToggle: () => selectedRow()?.canOpen === true,
    /** What the sidebar's live region says: Rust's sentence, set when the kind of state changes. */
    announcement: announcement as () => string,
    /** Whether "Sync now" can run. A quiet delta or a wait does not stop it (Rust queues one full sync).
     * Not: no status yet, the store is closed, a full sync runs, or one is queued already. */
    canSync,
    /** Whether an issue is open in the pane, so that Cmd+R can refresh it. */
    canRefresh: () => targetId() !== null,
    details,
    /** The shown issue, its relationships and the history (story 4.2). */
    shown,
    /** The row of an ID in the rows on screen, or `null`. */
    rowOf,
    /** Whether the rows on screen have this issue. */
    inRows: (id: string) => rowOf(id) !== null,
    /** Shows a found issue in the tree (story 6.1). */
    showFound,
  };
}

/** The state of the list. */
export type Issues = ReturnType<typeof createIssues>;
