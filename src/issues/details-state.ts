// The state of the details pane: which issue it shows, what Rust says about it, and the ORDER of the
// calls. Rust owns the details, every text and the rules for when to ask Jira (`ext/jira/src/detail*`,
// `sync/engine/details.rs`). This file only keeps the selection, the request numbers and the last answer.
//
// For each selected issue: first the saved details (`readDetails`: no network), then `refreshDetails`
// (Rust waits 300 ms, so passing over an issue sends nothing, and asks Jira only if the details are
// missing or old). A late answer for another issue, or an older request, is dropped: by issue ID and
// by request number, so it never replaces a newer selection. The old details stay on screen during a
// refresh and after a failure.

import { batch, effect, signal, untracked } from "nsh";
import type { DetailsRead, DetailsRefresh, DetailsView, RefreshOutcome } from "jira";

/** What the pane needs from a `Session`. A stand-in in a test has the same members. */
export interface DetailsSession {
  readDetails(issueId: string): Promise<DetailsRead>;
  refreshDetails(issueId: string, explicit: boolean): Promise<DetailsRefresh>;
  cancelDetails(): Promise<void>;
}

/** The last refresh that did not end well, with Rust's sentence. */
export interface Notice {
  outcome: RefreshOutcome;
  text: string;
}

/** The outcomes that change nothing on screen: the answer is for a request that another one replaced,
 * or the session closed, or the saved details were fresh. */
const QUIET: readonly RefreshOutcome[] = ["superseded", "stopped", "fresh"];

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Makes the pane's state. `session` is the window's session (it may not be open yet), `target` the
 * selected issue, and `revision` the revision of the list: a new one may mean that the issue changed, so
 * Rust is asked again (it asks Jira only if the saved issue is newer than the details). Call it in a
 * component: its effects end with it. */
export function createDetails(options: {
  session: () => DetailsSession | null;
  target: () => string | null;
  revision: () => number;
  /** False while another view is on screen: the pane then asks for nothing, and starts again when it is on. Default: on. */
  enabled?: () => boolean;
}) {
  const shownId = signal<string | null>(null);
  const view = signal<DetailsView | null>(null);
  const missing = signal<string | null>(null);
  const loaded = signal(false);
  const refreshing = signal(false);
  const notice = signal<Notice | null>(null);
  const readError = signal<string | null>(null);

  /** Counts selections: an answer for an older one is dropped. */
  let ticket = 0;
  /** Counts the refreshes of the selected issue: an answer for an older one is dropped. */
  let asked = 0;
  let current: string | null = null;
  let lastRevision = untracked(options.revision);
  /** The saved details changed (an open change) while the pane was off: read them again when it turns on. */
  let missedReread = false;

  const live = (id: string, t: number, n?: number) => t === ticket && id === current && (n === undefined || n === asked);

  async function ask(id: string, t: number, explicit: boolean) {
    const session = options.session();
    if (session === null) return;
    const n = ++asked;
    refreshing.set(true);
    try {
      const answer = await session.refreshDetails(id, explicit);
      if (!live(id, t, n) || answer.issueId !== id) return;
      batch(() => {
        if (answer.outcome === "updated" && answer.details !== null && answer.details !== undefined && answer.details.issueId === id) {
          view.set(answer.details);
          missing.set(null);
          notice.set(null);
        } else if (QUIET.includes(answer.outcome)) {
          if (answer.outcome === "fresh") notice.set(null);
        } else {
          notice.set({ outcome: answer.outcome, text: answer.text ?? "" });
        }
      });
    } catch (error) {
      if (live(id, t, n)) notice.set({ outcome: "failed", text: message(error) });
    } finally {
      if (live(id, t, n)) refreshing.set(false);
    }
  }

  async function open(id: string, t: number) {
    const session = options.session();
    if (session === null) {
      // The window's session is not open yet: the pane shows the row and waits for the next change.
      loaded.set(true);
      return;
    }
    try {
      const read = await session.readDetails(id);
      if (!live(id, t)) return;
      batch(() => {
        view.set(read.details ?? null);
        missing.set(read.text ?? null);
        loaded.set(true);
      });
    } catch (error) {
      if (!live(id, t)) return;
      batch(() => {
        readError.set(message(error));
        loaded.set(true);
      });
    }
    if (live(id, t)) await ask(id, t, false);
  }

  /** Reads the SAVED details of the shown issue again, with no network: Rust puts the open changes on them (`Session.readDetails`). The
   * old details stay until the answer comes. A late answer for another issue is dropped. Used when `onChanges` fires. */
  function reread() {
    const id = current;
    const session = options.session();
    if (id === null || session === null) return;
    if (!(options.enabled?.() ?? true)) {
      missedReread = true;
      return;
    }
    const t = ticket;
    void session.readDetails(id).then(
      (read) => {
        if (!live(id, t) || read.details === null || read.details === undefined) return;
        view.set(read.details);
      },
      () => {},
    );
  }

  /** The selection changed to `id` (an issue) or to nothing. */
  function select(id: string | null) {
    if (id === current) return;
    ticket++;
    asked++;
    current = id;
    batch(() => {
      shownId.set(id);
      view.set(null);
      missing.set(null);
      notice.set(null);
      readError.set(null);
      loaded.set(false);
      refreshing.set(false);
    });
    if (id === null) {
      void options.session()?.cancelDetails().catch(() => {});
      return;
    }
    void open(id, ticket);
  }

  // The selected issue changes: start again, and the pane goes back to the top.
  effect(() => {
    const id = options.target();
    const on = options.enabled?.() ?? true;
    untracked(() => {
      if (on) select(id);
      if (on && missedReread && current !== null) {
        missedReread = false;
        reread();
      }
    });
  });
  // The session opens after the first selection can exist (a saved selection): read again then. A new
  // revision may mean that the issue changed: ask Rust again, without reading, and keep what shows.
  effect(() => {
    const revision = options.revision();
    const on = options.enabled?.() ?? true;
    untracked(() => {
      if (!on || revision === lastRevision) return;
      lastRevision = revision;
      if (current !== null && untracked(loaded)) void ask(current, ticket, false);
    });
  });

  return {
    /** The issue the pane shows (`null` for none). It changes when the selection does. */
    id: shownId as () => string | null,
    /** The saved or fresh details, or `null`. */
    view: view as () => DetailsView | null,
    /** Why nothing is saved yet, in Rust's words. */
    missing: missing as () => string | null,
    /** The saved details were read (or could not be). */
    loaded: loaded as () => boolean,
    /** A refresh runs. The old details stay on screen. */
    refreshing: refreshing as () => boolean,
    /** The last refresh that did not end well. It never hides the details. */
    notice: notice as () => Notice | null,
    /** The saved details could not be read. */
    readError: readError as () => string | null,
    /** Cmd+R: ask Rust now (no wait, no freshness check) for the selected issue. Once for each call. */
    refresh() {
      const id = untracked(shownId);
      if (id === null || id !== current) return;
      void ask(id, ticket, true);
    },
    /** Reads the saved details again (an open change was made, checked or closed). */
    reread,
    /** Whether an issue is selected, so a refresh can run. */
    canRefresh: () => shownId() !== null,
  };
}

/** The state of the pane. */
export type Details = ReturnType<typeof createDetails>;
