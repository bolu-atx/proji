// The issue the details pane shows, its relationships, and the back and forward history (story 4.2).
// Rust owns the relationships and every text (`ext/jira/src/relations.rs`, `Session.readRelations`).
// This file keeps what a person chose: which issue is shown, which entry has the cursor, whether the
// relationships have the keyboard focus, and the order of the calls.
//
// How three things relate (docs/relationships.md, "Issue details"):
// - The LIST SELECTION (`issues-state.ts`) is the selected row of the list. It changes by hand, or when the
//   pane opens an issue that the rows can show.
// - The SHOWN issue is the one the details pane shows. It follows the selection (a new selection shows
//   that row again, also a click on the selected row), and an entry opened in the pane or a back or
//   forward step can set it to an issue that the list does not show. Then the list's selection and
//   view stay as they were, and the pane says so.
// - The HISTORY (`history.ts`) is a list of shown issues with the place in the pane. Only an issue that was
//   opened on purpose, or that stayed shown for `DWELL_MS` after a selection by hand, becomes a step.
//
// A read of the relationships is dropped if it is late: by issue, by request and by revision.

import { batch, cleanup, computed, effect, signal, untracked } from "nsh";
import type { RelEntry, RelationsRead, RelationsView } from "jira";

import * as history from "./history";

/** What the pane needs from a `Session`. */
export interface RelationsSession {
  readRelations(issueId: string): Promise<RelationsRead>;
}

/** An issue that was selected by hand must stay shown this long to become a step of the history. A
 * quick j or k, held or tapped, passes issues that stay shown for less. */
export const DWELL_MS = 700;

/** What the pane gives the state: the place in it, and a way back to a place. `details.tsx` sets them. */
export interface PaneHooks {
  /** The first visible row of the pane and how far into it the viewport starts. */
  place(): Promise<Pick<history.Place, "rowKey" | "offset">>;
  /** Scrolls an entry into view. */
  reveal(entryId: string): void;
}

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Makes the state. Call it in a component: its effects and its timer end with it. */
export function createShown(options: {
  session: () => RelationsSession | null;
  /** The ID of the selected row if it is an issue, else `null`. */
  selected: () => string | null;
  /** The revision of the list: a new one may mean that relationships changed. */
  revision: () => number;
  /** Makes the list select `id` if its rows can show it, opening the closed rows above it (`ancestors`) when
   * that makes it show. Never changes the filters. Gives true if the list now selects it. */
  showInList: (id: string, ancestors: readonly string[]) => Promise<boolean>;
  /** Moves the keyboard focus to the details pane. */
  focusDetails: () => void;
  /** False while the pane is not in use (another view shows, or the timeline's pane is closed): the state then
   * reads no relationships and adds no history step. When it turns on it catches up once. Default: on. */
  enabled?: () => boolean;
}) {
  const shownId = signal<string | null>(null);
  const view = signal<RelationsView | null>(null);
  const provisional = signal<RelEntry | null>(null);
  const active = signal<string | null>(null);
  const focused = signal(false);
  const trail = signal<history.History>(history.EMPTY);
  const restoring = signal<history.Place | null>(null);
  const readError = signal<string | null>(null);
  const hooks: PaneHooks = { place: () => Promise.resolve({ rowKey: null, offset: 0 }), reveal: () => {} };

  let reads = 0; // counts the reads: a late answer is dropped
  let moves = 0; // counts the moves to another issue: an older one stops when a newer starts
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastRevision = untracked(options.revision);
  const on = () => options.enabled?.() ?? true;
  /** A selection or a revision came while the state was off: do it once when it turns on. */
  let missedSelection = false;
  let missedRevision = false;
  cleanup(() => {
    clearTimeout(timer);
    moves++;
    reads++;
  });

  /** The relationships of the shown issue, once the answer for it is here. */
  const relations = computed(() => {
    const now = view();
    return now !== null && now.issueId === shownId() ? now : null;
  });
  const entriesOf = (of: RelationsView | null): RelEntry[] => of?.rows.flatMap((row) => (row.entry === null || row.entry === undefined ? [] : [row.entry])) ?? [];
  const entries = computed<RelEntry[]>(() => entriesOf(relations()));
  const entryById = (id: string): RelEntry | null => untracked(entries).find((entry) => entry.id === id) ?? null;

  /** After an answer: a cursor on an entry that is gone moves to the first one. With no entries the focus leaves them. */
  function fixCursor(next: RelationsView | null) {
    const list = entriesOf(next);
    const now = untracked(active);
    if (now !== null && !list.some((entry) => entry.entryId === now)) active.set(null);
    if (untracked(focused)) {
      if (list.length === 0) focused.set(false);
      else if (untracked(active) === null) active.set(list[0]!.entryId);
    }
  }

  async function load(id: string): Promise<RelationsView | null> {
    const session = options.session();
    if (session === null) return null;
    const mine = ++reads;
    try {
      const answer = await session.readRelations(id);
      const next = answer.relations ?? null;
      const old = untracked(view);
      const older = next !== null && old !== null && old.issueId === id && next.revision < old.revision;
      if (mine !== reads || id !== untracked(shownId) || older) return null;
      batch(() => {
        view.set(next);
        readError.set(next === null ? (answer.text ?? null) : null);
        fixCursor(next);
      });
      return next;
    } catch (error) {
      if (mine === reads && id === untracked(shownId)) readError.set(message(error));
      return null;
    }
  }

  /** Shows `id` (or nothing) in the pane. `place` is where to return to, for a back or forward step. */
  function setShown(id: string | null, place: history.Place | null = null): Promise<RelationsView | null> {
    reads++;
    batch(() => {
      shownId.set(id);
      view.set(null);
      readError.set(null);
      active.set(place?.active ?? null);
      restoring.set(place);
    });
    return id === null ? Promise.resolve(null) : load(id);
  }

  /** The list selection is `id` (an issue), or no issue. Called when the selection changes and when a row is
   * pressed again, so that the pane shows the selected row again. */
  function fromSelection(id: string | null) {
    if (!untracked(on)) {
      missedSelection = true;
      return;
    }
    if (id === untracked(shownId)) return;
    moves++;
    clearTimeout(timer);
    provisional.set(null);
    void setShown(id);
    // A person moved the selection: it becomes a step only if the issue stays shown for a moment.
    if (id !== null) {
      timer = setTimeout(() => {
        if (untracked(shownId) === id && untracked(on)) record();
      }, DWELL_MS);
    }
  }

  /** Records the shown issue as a step now (an issue that was opened on purpose). */
  function record() {
    if (!untracked(on)) return;
    const id = untracked(shownId);
    if (id !== null) trail.update((now) => history.record(now, id));
  }

  async function capture(): Promise<history.Place> {
    return { active: untracked(active), ...(await hooks.place()) };
  }

  /** Opens an issue on purpose: a step of the history, then the pane shows it, then the list follows if it can. */
  async function openIssue(id: string, from: RelEntry | null = null) {
    const mine = ++moves;
    clearTimeout(timer);
    if (untracked(shownId) !== null) {
      record(); // the issue on screen may not be a step yet
      const here = await capture();
      if (mine !== moves) return;
      trail.update((now) => history.place(now, here));
    }
    trail.update((now) => history.record(now, id));
    provisional.set(from ?? entryById(id));
    const found = await setShown(id);
    if (mine !== moves) return;
    await options.showInList(id, found?.ancestorIds ?? []);
  }

  /** A step back (-1) or forward (1). The pane shows exactly that issue, with the entry and the scroll position it had. */
  async function go(step: -1 | 1) {
    const mine = ++moves;
    clearTimeout(timer);
    record();
    const here = await capture();
    if (mine !== moves) return;
    trail.update((now) => history.place(now, here));
    const next = (step < 0 ? history.back : history.forward)(untracked(trail));
    const target = next === null ? null : history.current(next);
    if (next === null || target === null) return;
    trail.set(next);
    provisional.set(null);
    const found = await setShown(target.id, target.place);
    if (mine !== moves) return;
    await options.showInList(target.id, found?.ancestorIds ?? []);
  }

  effect(() => {
    const id = options.selected();
    untracked(() => fromSelection(id));
  });
  // A new revision: read again, and keep what shows until the answer comes.
  effect(() => {
    const revision = options.revision();
    untracked(() => {
      if (revision === lastRevision) return;
      if (!on()) {
        missedRevision = true;
        return;
      }
      lastRevision = revision;
      const id = shownId();
      if (id !== null) void load(id);
    });
  });
  // The state turns off: what is under way stops, and the 700 ms timer ends, so a hidden view adds no step. It turns on:
  // it catches up ONCE with the selection and the revision that it missed (nothing, if nothing changed).
  effect(() => {
    const now = on();
    untracked(() => {
      if (!now) {
        moves++;
        clearTimeout(timer);
        return;
      }
      if (missedSelection || untracked(shownId) === null) {
        missedSelection = false;
        fromSelection(options.selected());
      }
      if (missedRevision) {
        missedRevision = false;
        lastRevision = options.revision();
        const id = shownId();
        if (id !== null) void load(id);
      }
    });
  });

  const some = (value: string | null | undefined): string | null => (value === null || value === undefined ? null : value);
  const openById = (id: string | null) => {
    if (id !== null) void openIssue(id);
  };

  return {
    /** The issue the pane shows (`null` for none). */
    id: shownId as () => string | null,
    /** Its relationships, once read. */
    relations,
    /** What an opened entry said about the issue, until its own relationships arrive. */
    provisional: provisional as () => RelEntry | null,
    /** Reads the relationships of the shown issue again (an open change was made, checked or closed). A pane that is off reads once when it turns on. */
    reload() {
      if (!on()) {
        missedRevision = true;
        return;
      }
      const id = untracked(shownId);
      if (id !== null) void load(id);
    },
    /** Every entry in order. */
    entries,
    /** The entry ID with the cursor. */
    active: active as () => string | null,
    /** True while the relationships have the keyboard focus. */
    focused: focused as () => boolean,
    /** Rust's sentence when the relationships could not be read. */
    readError: readError as () => string | null,
    /** A place that a back or forward step waits to scroll to, or `null`. The pane applies it once its rows are there. */
    restoring: restoring as () => history.Place | null,
    /** The pane applied the place. */
    restored: () => restoring.set(null),
    hooks,
    fromSelection,
    /** Records the shown issue as a step now. */
    record,
    /** The keyboard focus is on the relationships: the first entry has the cursor if none has. */
    focusRelations() {
      const list = untracked(entries);
      if (list.length === 0) return;
      batch(() => {
        focused.set(true);
        if (untracked(active) === null || !list.some((entry) => entry.entryId === untracked(active))) active.set(list[0]!.entryId);
      });
      options.focusDetails();
      hooks.reveal(untracked(active)!);
    },
    canFocusRelations: () => entries().length > 0,
    /** The cursor goes to the next (1) or previous (-1) entry. It never changes the list's selection. */
    moveActive(step: 1 | -1) {
      const list = untracked(entries);
      if (list.length === 0) return;
      const at = list.findIndex((entry) => entry.entryId === untracked(active));
      const next = at < 0 ? 0 : Math.min(list.length - 1, Math.max(0, at + step));
      active.set(list[next]!.entryId);
      hooks.reveal(list[next]!.entryId);
    },
    /** Opens the entry with the cursor. */
    openActive() {
      const entry = untracked(entries).find((e) => e.entryId === untracked(active));
      if (entry !== undefined) void openIssue(entry.id, entry);
    },
    canOpenActive: () => entries().some((entry) => entry.entryId === active()),
    /** A press on an entry. */
    openEntry(entry: RelEntry) {
      batch(() => {
        focused.set(true);
        active.set(entry.entryId);
      });
      options.focusDetails();
      void openIssue(entry.id, entry);
    },
    /** The focus leaves the relationships (Esc), or the pane. */
    leave() {
      focused.set(false);
    },
    back: () => go(-1),
    forward: () => go(1),
    canBack: () => history.canBack(trail()),
    canForward: () => history.canForward(trail()),
    openParent: () => openById(some(relations()?.parentId)),
    canOpenParent: () => some(relations()?.parentId) !== null,
    openFirstChild: () => openById(some(relations()?.firstChildId)),
    canOpenFirstChild: () => some(relations()?.firstChildId) !== null,
    openFirstBlocker: () => openById(some(relations()?.firstOpenBlockerId)),
    canOpenFirstBlocker: () => some(relations()?.firstOpenBlockerId) !== null,
    /** Opens an issue by ID. The palette actions and the tests use it. */
    open: (id: string) => openIssue(id),
    /** The steps, as IDs, for tests and the tooltips. */
    steps: () => trail().steps.map((step) => step.id),
    /** The index of the current step. */
    at: () => trail().at,
  };
}

/** The state of the shown issue. */
export type Shown = ReturnType<typeof createShown>;
