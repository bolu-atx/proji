// The state of the find window (stories 6.1 and 6.2): what was typed, the rows that Rust answered, the Jira
// section, the highlight and the order of the calls. Rust owns the index, the ranking, every sentence and
// every rule about what is saved (`ext/jira/src/finder.rs`, `sync/engine/search.rs`). This file only orders the
// calls and keeps what the person chose.
//
// Rules, each with a test (`find.test.tsx`):
// - Typing asks at once. Only the answer to the NEWEST text shows (`seq`). An answer from an older revision of
//   the index never replaces a newer one: it is dropped and asked again.
// - A new revision (`changed`) asks again for the same text and keeps the highlighted row by ID. A row that is
//   gone leaves the highlight where `Command` puts it. Nothing else moves.
// - Jira is searched only when the person asks (`searchJira`, a row, or its key), never while typing. The next
//   page loads only on `moreJira`. Typing, closing the window or searching again cancels the old search (Rust
//   keeps the page token: TSX has only a search number). A late answer is dropped by `jiraSeq`.
// - Choosing a row hands a function to the window, which runs it AFTER it closed and the focus came back
//   (`choose`), like the palette does.
// - The rows on screen can be older than the text: after typing, the old rows stay until the answer (`shownText`
//   is the text of the rows). A choice made in that time never acts on an old row. Enter on an issue row WAITS for
//   the answer to the newest text, then opens the row that is highlighted THEN, once. Typing again, closing, an
//   error, an answer with no issue row, or the window opening again cancels it. "Search Jira" and "Load more" are
//   never started by a waiting choice: a row that shows them while the rows are old does nothing. A press on a row
//   that is not the highlighted one opens that row only if it is still in the new rows. Copy and Open in Jira
//   have no target while the rows are old.

import { batch, computed, signal, untracked } from "nsh";
import type { CommandItem, CommandRef } from "nsh/base";
import type { FindRead, FoundRow, JiraRead, JiraRow } from "jira";

import type { FindControls } from "./find-actions";

/** What the window needs from a `Session`. A stand-in in a test has the same members. */
export interface FindSession {
  find(query: { text: string }): Promise<FindRead>;
  startJiraSearch(text: string): Promise<JiraRead>;
  moreJiraSearch(number: number): Promise<JiraRead>;
  recheckJiraSearch(number: number): Promise<JiraRead>;
  cancelJiraSearch(): Promise<void>;
}

/** The IDs of the rows that are not issues. */
export const SEARCH_ROW = "search";
export const MORE_ROW = "more";
const ISSUE = "issue:";
const JIRA = "jira:";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Makes the state. Call it in a component. */
export function createFind(options: {
  session: () => FindSession | null;
  /** Shows a saved issue in the tree (story 6.1, rule 4). Runs after the window closed. */
  openSaved: (id: string, key: string) => void;
  /** Opens an issue in Jira. */
  openInJira: (key: string) => void;
  /** Copies an issue key. */
  copyKey: (key: string) => void;
}) {
  const open = signal(false);
  const text = signal("");
  const read = signal<FindRead | null>(null);
  const error = signal<string | null>(null);
  const loading = signal(false);
  const jira = signal<JiraRead | null>(null);
  const jiraBusy = signal(false);
  const jiraNote = signal<string | null>(null);
  const highlighted = signal<string | null>(null);
  /** The text that the rows in `read` answered. Not the text that is typed now, while an ask runs. */
  const shownText = signal<string | null>(null);

  let seq = 0; // the newest ask of the saved issues
  let jiraSeq = 0; // the newest request to Jira
  let shownRevision = 0;
  let olderAnswers = 0; // older answers in a row
  /** The last cancel. A new search waits for it: Rust could run them in the other order and forget the new search. */
  let cancelling: Promise<void> = Promise.resolve();
  let command: CommandRef | null = null;
  /** A choice that waits for the rows of the newest text. `follow`: it was the highlighted row, so the row highlighted then is meant. */
  let waiting: { id: string; follow: boolean; accept: (later: () => void) => void } | null = null;
  const fresh = () => untracked(shownText) === untracked(text);

  const rowsById = computed(() => new Map((read()?.rows ?? []).map((row) => [row.id, row] as const)));
  const jiraById = computed(() => new Map((jira()?.rows ?? []).map((row) => [row.id, row] as const)));
  /** The row that "Search Jira" shows: before a search, and after one that found nothing it could show. */
  const showsSearchRow = computed(() => {
    const now = jira();
    return (read()?.jiraText ?? null) !== null && !jiraBusy() && (now === null || (now.rows.length === 0 && now.outcome !== "noMatches"));
  });

  const items = computed<CommandItem[]>(() => {
    const now = read();
    if (now === null) return [];
    const out: CommandItem[] = now.rows.map((row) => ({ id: ISSUE + row.id, label: row.name, group: now.heading }));
    const section = jira();
    if (section !== null) for (const row of section.rows) out.push({ id: JIRA + row.id, label: row.name, group: "From Jira" });
    if (showsSearchRow() && now.jiraText !== null && now.jiraText !== undefined) out.push({ id: SEARCH_ROW, label: now.jiraText, group: "From Jira" });
    if (section?.more === true && !jiraBusy()) out.push({ id: MORE_ROW, label: section.moreText ?? "Load more from Jira", group: "From Jira" });
    return out;
  });

  /** The row that is highlighted, if it is an issue (saved or from Jira). */
  const current = computed<{ id: string; key: string; saved: boolean; jira: boolean } | null>(() => {
    const id = highlighted();
    if (id === null || shownText() !== text()) return null;
    if (id.startsWith(ISSUE)) {
      const row = rowsById().get(id.slice(ISSUE.length));
      return row === undefined ? null : { id: row.id, key: row.key, saved: true, jira: false };
    }
    if (id.startsWith(JIRA)) {
      const row = jiraById().get(id.slice(JIRA.length));
      return row === undefined ? null : { id: row.id, key: row.key, saved: row.saved, jira: true };
    }
    return null;
  });

  /** After new rows arrive: the row that was highlighted stays highlighted, if it is still there. */
  function keep(id: string | null, fallback: string | null = null) {
    const wanted = [id, fallback].find((one) => one !== null && untracked(items).some((item) => item.id === one));
    if (wanted === undefined || wanted === null) return;
    requestAnimationFrame(() => {
      if (untracked(open) && untracked(highlighted) !== wanted) command?.highlight(wanted);
    });
  }

  /** Asks Rust for the saved issues that match the text now. `keepId` is the row to keep highlighted. */
  function ask(keepId: string | null) {
    const session = options.session();
    if (session === null || !untracked(open)) return;
    const mine = ++seq;
    const wanted = untracked(text);
    loading.set(true);
    session.find({ text: wanted }).then(
      (answer) => {
        if (mine !== seq || !untracked(open)) return; // a newer text was typed, or the window closed
        if (answer.revision < shownRevision && olderAnswers === 0) {
          olderAnswers++;
          ask(keepId); // an older index answered: its rows never replace newer ones
          return;
        }
        // Two older answers in a row: the saved data was replaced, and its revisions start again. Never ask forever.
        olderAnswers = 0;
        shownRevision = answer.revision;
        batch(() => {
          read.set(answer);
          shownText.set(wanted);
          error.set(null);
          loading.set(false);
        });
        keep(keepId);
        settleWaiting();
        const section = untracked(jira);
        // The saved flags of the Jira rows follow the new revision, by ID, in Rust.
        if (section !== null && !untracked(jiraBusy)) void recheck(section.number);
      },
      (failure) => {
        if (mine !== seq) return;
        waiting = null; // an error: nothing opens later by surprise
        batch(() => {
          error.set(message(failure));
          loading.set(false);
        });
      },
    );
  }

  /** The rows now match the typed text: a waiting choice acts on the row that is highlighted after the next frame, once. */
  function settleWaiting() {
    const wait = waiting;
    if (wait === null) return;
    requestAnimationFrame(() => {
      if (waiting !== wait || !untracked(open) || !fresh()) return; // cancelled, closed, or the text changed again
      waiting = null;
      const target = wait.follow ? untracked(highlighted) : wait.id;
      if (target === null || target === SEARCH_ROW || target === MORE_ROW || !untracked(items).some((item) => item.id === target)) return;
      const later = resolve(target);
      if (later !== null) wait.accept(later);
    });
  }

  async function recheck(number: number) {
    const session = options.session();
    if (session === null) return;
    const mine = jiraSeq;
    try {
      const answer = await session.recheckJiraSearch(number);
      if (mine !== jiraSeq || answer.outcome !== "loaded" || untracked(jira)?.number !== number) return;
      jira.set(answer);
    } catch {
      // The old flags stay. The next change asks again.
    }
  }

  /** Cancels the running or shown Jira search. Rust forgets it and its page token. */
  function cancelJira() {
    jiraSeq++;
    const had = untracked(jira) !== null || untracked(jiraBusy);
    batch(() => {
      jira.set(null);
      jiraBusy.set(false);
      jiraNote.set(null);
    });
    const session = options.session();
    if (had && session !== null) cancelling = Promise.all([cancelling, session.cancelJiraSearch()]).then(
      () => {},
      () => {},
    );
  }

  function apply(answer: JiraRead, mine: number, fallback: string | null, keepId: string | null) {
    if (mine !== jiraSeq) return; // new text, a closed window or a newer search
    if (answer.outcome === "superseded" || answer.outcome === "stopped") {
      jiraBusy.set(false);
      return;
    }
    batch(() => {
      jira.set(answer);
      jiraBusy.set(false);
      jiraNote.set(null);
    });
    keep(keepId, fallback);
  }

  async function searchJira() {
    const session = options.session();
    const wanted = untracked(text).trim();
    if (session === null || wanted === "" || !untracked(open)) return;
    const mine = ++jiraSeq;
    batch(() => {
      jira.set(null);
      jiraNote.set(null);
      jiraBusy.set(true);
    });
    try {
      await cancelling;
      if (mine !== jiraSeq) return;
      const answer = await session.startJiraSearch(wanted);
      apply(answer, mine, answer.rows[0] === undefined ? null : JIRA + answer.rows[0].id, null);
    } catch (failure) {
      if (mine !== jiraSeq) return;
      batch(() => {
        jiraBusy.set(false);
        jiraNote.set(message(failure));
      });
    }
  }

  async function moreJira() {
    const session = options.session();
    const now = untracked(jira);
    if (session === null || now === null || !now.more || untracked(jiraBusy)) return;
    const mine = ++jiraSeq;
    jiraBusy.set(true);
    try {
      const answer = await session.moreJiraSearch(now.number);
      apply(answer, mine, answer.rows[now.rows.length] === undefined ? null : JIRA + answer.rows[now.rows.length]!.id, null);
    } catch (failure) {
      if (mine !== jiraSeq) return;
      batch(() => {
        jiraBusy.set(false);
        jiraNote.set(message(failure));
      });
    }
  }

  /** What a choice of this row does now: starts a Jira search or loads more (and gives null), or gives what to run after the window closed. */
  function resolve(id: string): (() => void) | null {
    if (id === SEARCH_ROW) {
      void searchJira();
      return null;
    }
    if (id === MORE_ROW) {
      void moreJira();
      return null;
    }
    if (id.startsWith(ISSUE)) {
      const row = untracked(rowsById).get(id.slice(ISSUE.length));
      return row === undefined ? null : () => options.openSaved(row.id, row.key);
    }
    if (id.startsWith(JIRA)) {
      const row = untracked(jiraById).get(id.slice(JIRA.length));
      if (row === undefined) return null;
      // A saved one opens in the tree, from the saved data. One that is not saved opens only in Jira.
      return row.saved ? () => options.openSaved(row.id, row.key) : () => options.openInJira(row.key);
    }
    return null;
  }

  /** The ids of the rows that can be highlighted, in order. */
  const ids = () => untracked(items).map((item) => item.id);

  /** What the window's actions do, but opening it: the layer of the layout does that (`find-host.tsx`). */
  const controls: Omit<FindControls, "toggle" | "bringForward"> = {
    isOpen: () => open(),
    move(step) {
      const list = ids();
      if (list.length === 0) return;
      const at = list.indexOf(untracked(highlighted) ?? "");
      const next = at < 0 ? (step > 0 ? 0 : list.length - 1) : (at + step + list.length) % list.length;
      command?.highlight(list[next]!);
    },
    searchJira: () => void searchJira(),
    canSearchJira: () => text().trim() !== "",
    openInJira() {
      const row = untracked(current);
      if (row !== null) options.openInJira(row.key);
    },
    copyKey() {
      const row = untracked(current);
      if (row !== null) options.copyKey(row.key);
    },
    hasResult: () => current() !== null,
  };

  return {
    controls,
    items,
    text: text as () => string,
    read: read as () => FindRead | null,
    jira: jira as () => JiraRead | null,
    jiraBusy: jiraBusy as () => boolean,
    jiraNote: jiraNote as () => string | null,
    error: error as () => string | null,
    loading: loading as () => boolean,
    highlighted: highlighted as () => string | null,
    current,
    rowOf: (id: string): FoundRow | JiraRow | null => {
      if (id.startsWith(ISSUE)) return rowsById().get(id.slice(ISSUE.length)) ?? null;
      if (id.startsWith(JIRA)) return jiraById().get(id.slice(JIRA.length)) ?? null;
      return null;
    },
    /** The window gave its `Command`, to move the highlight. */
    setCommand(next: CommandRef) {
      command = next;
    },
    /** The window opened: an empty search, which shows what Rust gives for no text. */
    opened() {
      seq++;
      shownRevision = 0;
      waiting = null;
      batch(() => {
        open.set(true);
        text.set("");
        read.set(null);
        shownText.set(null);
        error.set(null);
        highlighted.set(null);
      });
      cancelJira();
      ask(null);
    },
    /** The window closed: what runs stops, and a late answer is dropped. */
    closed() {
      seq++;
      waiting = null;
      command = null; // a kept ref keeps the closed `Command` and its Escape binding alive (docs/nsh.md). The next opening gives a new one.
      batch(() => {
        open.set(false);
        loading.set(false);
        read.set(null);
        shownText.set(null);
      });
      cancelJira();
    },
    /** The person typed, or Escape cleared the field. New text cancels the Jira search. */
    setText(next: string) {
      if (next === untracked(text)) return;
      waiting = null;
      text.set(next);
      cancelJira();
      ask(null);
    },
    /** The highlight moved. */
    highlight: (id: string | null) => highlighted.set(id),
    /** Asks again: the "try again" button of a failed read. */
    retry: () => ask(untracked(highlighted)),
    /** A new revision of the saved issues: asks again for the same text, and keeps the highlighted row. */
    changed() {
      if (untracked(open)) ask(untracked(highlighted));
    },
    /** A row was chosen. `accept` gets what to run after the window closed; it is not called when the window stays open
     * (Search Jira, Load more), the row is not an issue, or the rows are older than the text and the choice waits or is dropped. */
    choose(id: string, accept: (later: () => void) => void) {
      if (!fresh()) {
        // The rows are older than the text: never act on one of them.
        if (id.startsWith(ISSUE) || id.startsWith(JIRA)) waiting = { id, follow: id === untracked(highlighted), accept };
        return;
      }
      const later = resolve(id);
      if (later !== null) accept(later);
    },
  };
}

/** The state of the find window. */
export type Find = ReturnType<typeof createFind>;
