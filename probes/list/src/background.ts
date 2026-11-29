// Rust owns the store, revisions and worker. TSX owns view state and this single-flight reader.
import { batch, cleanup, effect, signal } from "nsh";
import { Application, currentWindow } from "nsh/desktop";
import { Background, Fixture, type Feed, type RevisionEvent, type ListSnapshot, type StoredIssue } from "list-native";
import { preserveAnchor } from "./anchor";
import { expanded, issues, items, selectedId, SEED, tree, treeImpl } from "./state";
import { parentIds } from "./model";

export const backgroundOn = signal(false);
export const backgroundStatus = signal("off");
export const backgroundError = signal("");
/** Why the writer could not save its last batch. A later successful save clears it. It is separate
 * from `backgroundError`, which is about reads: one never clears the other. */
export const saveError = signal("");
/** Saves that failed in this session, even ones a later save made good, and the last message. */
export const saveFailures = signal(0);
export const lastSaveError = signal("");
export const shownRevision = signal(0);
export const readsStarted = signal(0);
export const notifications = signal(0);
export const combinedEvents = signal(0);
let active: Session | null = null;
let generation = 0;

/** Whether two stored copies of an issue hold the same values. */
function same(a: StoredIssue, b: StoredIssue): boolean {
  const x = a.issue, y = b.issue;
  return a.position === b.position && x.id === y.id && x.key === y.key && x.project === y.project
    && x.parentId === y.parentId && x.level === y.level && x.issueType === y.issueType
    && x.status === y.status && x.statusCategory === y.statusCategory && x.title === y.title;
}

// Only the rows in the snapshot are compared with the ones held. An equal row keeps the old object
// in `records` and so in `issues`: unchanged issues are never rebuilt or compared again.
function publish(snapshot: ListSnapshot, records: Map<string, StoredIssue>) {
  const before = items();
  const selected = selectedId();
  const previousParents = new Set(parentIds(tree()));
  let changed = snapshot.removed.length > 0;
  for (const id of snapshot.removed) records.delete(id);
  for (const row of snapshot.issues) {
    const old = records.get(row.issue.id);
    if (old && same(old, row)) continue;
    records.set(row.issue.id, row);
    changed = true;
  }
  const rows = changed
    ? [...records.values()].sort((a, b) => a.position - b.position || (a.issue.id < b.issue.id ? -1 : a.issue.id > b.issue.id ? 1 : 0)).map(({ issue }) => issue)
    : issues();
  batch(() => {
    if (changed) issues.set(rows);
    // New parents start open; existing closed parents and groups stay closed.
    if (changed) {
      const more = new Set(expanded());
      for (const id of parentIds(tree())) if (!previousParents.has(id)) more.add(id);
      expanded.set(more);
    }
    const exists = new Set(rows.map((r) => r.id));
    if (selected && !selected.startsWith("status:") && !exists.has(selected)) {
      const visible = new Set(items().map((r) => r.id));
      const at = before.findIndex((r) => r.id === selected);
      const candidates = [...before.slice(at + 1), ...before.slice(0, at).reverse()];
      selectedId.set(candidates.find((r) => visible.has(r.id))?.id ?? items()[0]?.id ?? null);
    }
    shownRevision.set(snapshot.revision);
  });
}

export class Session {
  private stopped = false;
  private pending = false;
  private reading: Promise<void> | null = null;
  private stopListener: (() => void) | null = null;
  private records = new Map<string, StoredIssue>();
  private ticket: number;
  feed: Feed | null = null;

  constructor(private observe?: (event: RevisionEvent) => void) { this.ticket = ++generation; }
  current = () => !this.stopped && this.ticket === generation;

  async start(interval = 250, size = 100, beforeSubscribe?: (feed: Feed) => Promise<unknown>) {
    backgroundError.set(""); saveError.set(""); saveFailures.set(0); lastSaveError.set(""); backgroundStatus.set("starting");
    const feed = await Background.open(SEED, size, interval);
    this.feed = feed;
    if (!this.current()) { await feed.stop(); return; }
    // Tests commit here, before the listener exists, to prove that the first read still sees it.
    await beforeSubscribe?.(feed);
    // Subscribe first, then read. A pre-subscription commit is part of the first snapshot.
    this.stopListener = feed.onRevision((event) => {
      if (!this.current()) return;
      if (this.drop?.(event)) return;
      this.events.push(event);
      this.observe?.(event);
      notifications.update((v) => v + 1);
      combinedEvents.update((v) => v + event.combined);
      saveError.set(event.error ?? "");
      if (event.failures > 0) {
        saveFailures.update((n) => n + event.failures);
        lastSaveError.set(event.lastError ?? "");
        this.failedSaves += event.failures;
      }
      // A failed save changed nothing, so it needs no read, unless saves before it did.
      if (!event.error || event.revision > shownRevision()) this.request();
    });
    backgroundOn.set(true);
    await this.request();
    if (this.current()) backgroundStatus.set("running");
  }

  /** Every change event this session received, for the soak's final check. */
  readonly events: RevisionEvent[] = [];
  /** Reads that failed, and saves that failed, since the session started, even if a later one
   * made them good. */
  readFailures = 0;
  failedSaves = 0;
  /** Test hook: returns true to drop an event, as if it were never delivered. */
  drop: ((event: RevisionEvent) => boolean) | null = null;
  /** Test hook: runs at the end of a read loop, right after `reading` is cleared. */
  idle: (() => void) | null = null;

  request(): Promise<void> {
    this.pending = true;
    if (this.reading) return this.reading;
    let finished = false;
    const read = async () => {
      for (;;) {
        // The last check and the clearing of `reading` happen in one turn: a request() made after
        // this point starts a new read, and one made before it sets `pending` for this loop.
        if (!(this.pending && this.current() && this.feed)) {
          finished = true;
          this.reading = null;
          this.idle?.();
          return;
        }
        this.pending = false;
        try {
          readsStarted.update((v) => v + 1);
          const snapshot = this.records.size === 0 ? await this.feed.list() : await this.feed.changes(shownRevision());
          if (!this.current()) continue;
          if (snapshot.revision < shownRevision()) continue;
          await preserveAnchor(() => publish(snapshot, this.records), this.current);
          if (this.current()) backgroundError.set("");
        } catch (error) {
          if (this.current()) { this.readFailures++; backgroundError.set(String(error)); }
          // Old rows stay visible. A queued or subsequent event retries the read.
        }
      }
    };
    const running = read();
    if (!finished) this.reading = running;
    return running;
  }

  async settled() { while (this.reading) await this.reading; }

  async stop() {
    if (!this.stopped) {
      this.stopped = true;
      this.stopListener?.(); this.stopListener = null;
    }
    if (this.feed) await this.feed.stop();
  }
}

export async function startBackground(interval = 250, size = 100): Promise<Session> {
  await stopBackground();
  shownRevision.set(0); notifications.set(0); combinedEvents.set(0);
  const session = new Session(); active = session;
  try { await session.start(interval, size); }
  catch (error) { if (session.current()) { backgroundError.set(String(error)); backgroundStatus.set("error"); } await session.stop(); }
  return session;
}

export async function stopBackground() {
  const previous = active; active = null;
  if (previous) await previous.stop();
  backgroundOn.set(false); backgroundStatus.set("off");
}

export function toggleBackground() {
  if (treeImpl() !== "flat-list") return;
  void (active ? stopBackground() : startBackground()).catch((e) => backgroundError.set(String(e)));
}

export function ownBackground() {
  const window = currentWindow();
  const stop = () => { void stopBackground().catch((e) => console.error(e)); };
  cleanup(stop);
  cleanup(Application.on("quit", stopBackground));
  let wasOpen = false;
  effect(() => {
    if (window.state() !== null) wasOpen = true;
    else if (wasOpen) stop();
  });
}

let userRound = 0;
/** One change in the writer thread: the user's "Update 100" edits the title and status of the
 * issues that still exist, from the rows the database holds now. */
export async function updateSession100(session: Session, round: number) {
  await session.feed!.applyEdits(Fixture.updates(SEED, round));
  await session.request();
}

/** The existing user action writes through the temporary store while a session is active. */
export function updateBackground100(after: () => void): boolean {
  const session = active;
  if (!session?.feed || !backgroundOn()) return false;
  void updateSession100(session, ++userRound)
    .then(() => { if (session.current()) after(); })
    .catch((error) => { if (session.current()) backgroundError.set(String(error)); });
  return true;
}
