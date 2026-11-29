// The state of the issue list. Rust owns the saved issues and every rule about them: it returns
// rows that are ready to draw (`Session.readView`). This file owns only what a person chose: the
// view, the layout, the closed rows, the selected ID, and the order of the calls.
//
// Selection moves with the rows TSX already has, so j and k never wait for Rust. Everything that
// needs data (a view, a layout, a closed row) asks for a new read. One read runs at a time, and the
// old rows stay on screen until the new ones arrive (`read-loop.ts`).

import { batch, cleanup, Clipboard, computed, openUrl, signal, untracked } from "nsh";
import { Application } from "nsh/desktop";
import { Views } from "jira";
import type { ChangeEvent, Layout, StartResult, SyncStatus, ViewQuery, ViewRead, ViewRow } from "jira";

import { DEFAULT_LAYOUT, DEFAULT_VIEW, loadChoices, saveClosed, saveLayout, saveView } from "./choices";
import { createReader } from "./read-loop";
import { preserveAnchor, reveal } from "./scroll-hooks";
import { LABELS_MIN_WIDTH } from "./sizes";

/** What the list needs from a `Session`. A stand-in in a test has the same members. */
export interface SessionLike {
  onChange(listener: (value: ChangeEvent) => void): () => void;
  onStatus(listener: (value: SyncStatus) => void): () => void;
  status(): Promise<SyncStatus>;
  readView(query: ViewQuery): Promise<ViewRead>;
  startSyncIfNeeded(): Promise<StartResult>;
  startSync(): Promise<StartResult>;
  close(): Promise<void>;
}

/** How long a message about an action stays. */
const NOTICE_MS = 6000;

/** What the main area shows. */
export type Mode = "loading" | "list" | "setup" | "syncing" | "error" | "empty" | "failed";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Makes the state and starts the session. Call it in a component: the session closes with it.
 * `syncNow` starts the sync with `startSync()` instead of `startSyncIfNeeded()`, for the start right
 * after onboarding saved new settings (the projects may have changed). The start calls only one of them. */
export function createIssues(options: { open: () => Promise<SessionLike>; syncNow?: boolean }) {
  const read = signal<ViewRead | null>(null);
  const view = signal(DEFAULT_VIEW);
  const layouts = signal<Record<string, Layout>>({});
  const closedByView = signal<Record<string, string[]>>({});
  const selectedId = signal<string | null>(null);
  const status = signal<SyncStatus | null>(null);
  const readError = signal<string | null>(null);
  const loading = signal(true);
  const notice = signal<string | null>(null);
  const width = signal(0);

  let session: SessionLike | null = null;
  let closed = false;
  let scrollToSelection = false;
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  /** The window sets this: it moves the keyboard focus to the list. */
  const focus = { main: () => {} };

  const rows = computed<readonly ViewRow[]>(() => read()?.rows ?? []);
  const index = computed(() => {
    const map = new Map<string, number>();
    rows().forEach((row, at) => map.set(row.id, at));
    return map;
  });
  const wantedLayout = computed(() => layouts()[view()] ?? DEFAULT_LAYOUT);
  /** The layout of the rows on screen. It follows a change when the new rows arrive. */
  const layout = computed<Layout>(() => read()?.layout ?? wantedLayout());
  const selectedRow = computed<ViewRow | null>(() => {
    const id = selectedId();
    const at = id === null ? undefined : index().get(id);
    return at === undefined ? null : (rows()[at] ?? null);
  });
  const attention = computed(() => read()?.attention ?? null);
  const needsSetup = computed(() => attention()?.setup === true);
  const mode = computed<Mode>(() => {
    const now = read();
    if (now === null) return loading() ? "loading" : "failed";
    if (now.rows.length > 0) return "list";
    if (now.hasSaved) return "empty"; // other views have issues: a problem is only a banner
    if (now.attention?.setup === true) return "setup";
    if (status()?.state === "running") return "syncing";
    if (now.attention !== undefined && now.attention !== null) return "error";
    return "empty";
  });

  const query = (): ViewQuery =>
    untracked(() => {
      const id = selectedId();
      return {
        view: view(),
        layout: wantedLayout(),
        closed: closedByView()[view()] ?? [],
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

  function say(text: string | null) {
    clearTimeout(noticeTimer);
    notice.set(text);
    if (text !== null) noticeTimer = setTimeout(() => notice.set(null), NOTICE_MS);
  }

  function onStatus(next: SyncStatus) {
    const before = untracked(status);
    status.set(next);
    // The end of a sync, or a new failure, changes `attention`: read again.
    if (before === null || before.state !== next.state || (before.lastFailure === null || before.lastFailure === undefined) !== (next.lastFailure === null || next.lastFailure === undefined)) {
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
    const choices = await saved;
    if (closed) return;
    batch(() => {
      view.set(choices.view);
      layouts.set(choices.layouts);
      closedByView.set(choices.closed);
    });
    // Listen before the first read, so that no change is missed.
    stops.push(opened.onChange(() => reader.request()));
    stops.push(opened.onStatus(onStatus));
    reader.request();
    try {
      const first = await opened.status();
      if (closed) return;
      status.set(first);
      // A store that could not open has nothing to sync. Saved issues show without the network.
      if (first.state !== "closed") {
        const started = await (options.syncNow === true ? opened.startSync() : opened.startSyncIfNeeded());
        if (closed) return;
        status.set(started.status);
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
    clearTimeout(noticeTimer);
    stops.splice(0).forEach((stop) => stop());
    void session?.close().catch(() => {});
  });
  // Quitting the app does not always close the window first. Stop the sync here too.
  cleanup(Application.on("quit", () => session?.close().catch(() => {})));
  void start();

  const ids = (): string[] => closedByView()[view()] ?? [];
  function setClosed(next: string[]) {
    const name = untracked(view);
    closedByView.update((now) => ({ ...now, [name]: next }));
    saveClosed(name, next);
    reader.request();
  }
  const isClosed = (id: string) => untracked(ids).includes(id);

  function select(id: string) {
    selectedId.set(id);
  }
  function selectAndShow(id: string) {
    selectedId.set(id);
    void reveal(id);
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
    goTo(next: string) {
      focus.main();
      if (next === untracked(view)) return;
      view.set(next);
      saveView(next);
      scrollToSelection = true;
      reader.request();
    },
    showList() {
      focus.main();
    },
    /** Reads the saved issues again. */
    reload() {
      reader.request();
    },
    async syncNow() {
      const open = session;
      if (open === null) return;
      try {
        const result = await open.startSync();
        if (closed) return;
        status.set(result.status);
        say(result.problem === null || result.problem === undefined ? null : `${result.problem.title}. ${result.problem.fix}`);
      } catch (error) {
        say(message(error));
      }
    },
    async openInJira() {
      const row = untracked(selectedRow);
      if (row === null || row.kind !== "issue") return;
      let url: string;
      try {
        url = await Views.issueUrl(row.key);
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
      say(Views.resultText("openInJira", row.key, opened));
    },
    async copyKey() {
      const row = untracked(selectedRow);
      if (row === null || row.kind !== "issue") return;
      let copied = false;
      try {
        copied = (await Clipboard.writeText(row.key)) !== "failed";
      } catch {
        copied = false;
      }
      say(Views.resultText("copyKey", row.key, copied));
    },
  };

  return {
    controls,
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
    notice: notice as () => string | null,
    labelsShown: computed(() => width() >= LABELS_MIN_WIDTH),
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
    /** Whether the keys of a row can run: there is a selected row of that kind. */
    hasIssue: () => selectedRow()?.kind === "issue",
    canToggle: () => selectedRow()?.canOpen === true,
    /** Whether "Sync now" can run: the store is open and no sync runs. */
    canSync: () => status() !== null && status()?.state === "idle",
    isRunning: () => status()?.state === "running",
  };
}

/** The state of the list. */
export type Issues = ReturnType<typeof createIssues>;
