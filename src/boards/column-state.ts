// The "Move to column…" menu of Sprint (story 8.4, point 3). One card only. First the person
// chooses a column, except the card's own lane and lanes without status IDs; then Rust's list
// from `columnMoves(issueId, statusIds)`; then the person chooses. `changeStatus` with the list
// number that `columnMoves` returned is the only call that sends: if Jira needs more fields or
// allows nothing, Rust's words show with the existing way to open the issue in Jira, and nothing
// is sent. Even a single allowed change needs the person's choice: opening the menu or loading
// the list never sends.
//
// Rules, copied from `status-state.ts`:
// - The menu is opened for ONE issue ID and keeps it, with the board and the lane it opened with.
//   A selection or a board that changed later never moves a send to another issue: choosing for
//   another board closes the menu and sends nothing.
// - The list carries a number: a choice sends that number and the change ID of the chosen row,
//   never a row by position, and never another list's number.
// - A choice is sent once: a second press while it runs is ignored. Only the end of the send turns
//   `choosing` off. Going back, closing, opening again and another board never do, so one choice at
//   most is being sent. Rust answers `notSent` for
//   an old list: the menu says so in Rust's words and loads the list again. It NEVER sends
//   another choice by itself.
// - Only a `done` answer closes the menu. After any other answer no more choice is sent until the menu is opened again (`OPEN_AGAIN`).
//   A late answer never changes what another menu shows.

import { batch, signal, untracked } from "nsh";
import type { AllowedChanges, WriteAnswer } from "jira";

import { about, accepted, answeredLate, failure, NOT_OPEN, OPEN_AGAIN, unknownResult, type MenuContext, type Subject } from "../changes/menu-context";

export type ColumnPhase = "columns" | "loading" | "ready" | "failed" | "unavailable";

/** Said when a press cannot send because an earlier choice is still being sent. */
export const ALREADY_SENDING = "A change is being sent. Wait for its answer, then choose again.";

/** A lane the card can go to: everything `columnMoves` needs, saved when the menu opens. */
export interface ColumnTarget {
  lane: number;
  title: string;
  statusIds: string[];
}

/** Makes the state of the column menu. `boardOf` is the chosen board, read again on every send. */
export function createColumnMenu(ctx: MenuContext, boardOf: () => number | null) {
  const subject = signal<Subject | null>(null);
  const board = signal<number | null>(null);
  const targets = signal<ColumnTarget[]>([]);
  const column = signal<ColumnTarget | null>(null);
  const phase = signal<ColumnPhase>("columns");
  const list = signal<AllowedChanges | null>(null);
  const text = signal<string | null>(null);
  const result = signal<WriteAnswer | null>(null);
  const choosing = signal(false);
  const spent = signal(false); // a send did not end `done`: see `OPEN_AGAIN`. Going back to the columns does not clear it.
  let seq = 0; // counts opens, columns and closes: a late answer is dropped
  let opening = 0; // counts opens and closes only: an answer locks the menu of the opening that sent it, also after "back"

  function open(target: Subject, lanes: ColumnTarget[]) {
    seq++;
    opening++;
    batch(() => {
      subject.set(target);
      board.set(boardOf());
      targets.set(lanes);
      column.set(null);
      list.set(null);
      text.set(null);
      result.set(null);
      spent.set(false);
      phase.set("columns");
    });
    const here = ctx.session()?.changesAvailable();
    if (here !== undefined && !here.available) {
      batch(() => {
        phase.set("unavailable");
        text.set(here.text ?? null);
      });
    }
  }

  function closed() {
    seq++;
    opening++;
    batch(() => {
      subject.set(null);
      board.set(null);
      targets.set([]);
      column.set(null);
      list.set(null);
      text.set(null);
      result.set(null);
      phase.set("columns");
    });
  }

  async function load() {
    const session = ctx.session();
    const target = untracked(subject);
    const lane = untracked(column);
    if (session === null) {
      // The window's session is not open: say so, instead of showing the column list again with no
      // explanation (the same words as the other change screens).
      if (target !== null && lane !== null) {
        batch(() => {
          text.set(NOT_OPEN);
          phase.set("failed");
        });
      }
      return;
    }
    if (target === null || lane === null) return;
    const available = session.changesAvailable();
    if (!available.available) {
      batch(() => {
        phase.set("unavailable");
        text.set(available.text ?? null);
      });
      return;
    }
    const mine = ++seq;
    phase.set("loading");
    try {
      const answer = await session.columnMoves(target.id, lane.statusIds);
      if (mine !== seq || untracked(subject)?.id !== target.id || answer.issueId !== target.id) return; // another lane, issue or a closed menu
      batch(() => {
        list.set(answer);
        text.set(answer.text ?? null);
        phase.set("ready");
      });
    } catch (error) {
      if (mine !== seq) return;
      batch(() => {
        text.set(failure(error));
        phase.set("failed");
      });
    }
  }

  /** Chooses the lane, then shows what Rust's list allows. A board that changed behind the menu closes it and sends nothing. */
  function chooseColumn(next: ColumnTarget) {
    if (untracked(subject) === null || untracked(board) !== boardOf()) {
      ctx.close();
      return;
    }
    column.set(next);
    void load();
  }

  /** Back to the columns: a pending load is dropped. */
  function back() {
    if (untracked(subject) === null) return;
    seq++;
    batch(() => {
      column.set(null);
      list.set(null);
      result.set(null);
      phase.set("columns");
    });
  }

  async function choose(changeId: string) {
    const session = ctx.session();
    const now = untracked(list);
    const target = untracked(subject);
    if (untracked(choosing)) {
      // The row stays pressable while a choice runs (so the keyboard, the mouse and the palette
      // agree) and says why this press sends nothing.
      ctx.say(ALREADY_SENDING);
      return;
    }
    if (session === null || now === null || target === null || untracked(phase) !== "ready") return;
    if (untracked(board) !== boardOf()) {
      ctx.close();
      return;
    }
    const row = now.changes.find((one) => one.id === changeId);
    if (row === undefined) return;
    if (untracked(spent)) {
      ctx.say(OPEN_AGAIN); // the row stays pressable, and says why this press does nothing
      return;
    }
    if (row.openInJira) {
      ctx.openInJira(target.key);
      return;
    }
    if (!row.canChoose) return;
    choosing.set(true);
    const title = about(target.key, row.toName);
    const mine = seq;
    const sentIn = opening;
    let answer: WriteAnswer;
    try {
      answer = await session.changeStatus(target.id, now.list, changeId);
    } catch (error) {
      // The error may come after the request was sent: the result is not known.
      const words = unknownResult(error);
      choosing.set(false);
      if (sentIn === opening) spent.set(true);
      if (mine === seq) {
        batch(() => {
          text.set(words);
          phase.set("failed");
        });
      } else ctx.say(words, { title, sticky: true });
      return;
    }
    // The menu may have closed meanwhile, or another read (a reload) took its place. The change is real: the views
    // read again, and the notice says it. A late answer of a closed menu must never let a second press through
    // in the menu that is open now.
    if (mine !== seq) {
      choosing.set(false);
      if (sentIn === opening) spent.set(!accepted(answer));
      answeredLate(ctx, answer, title);
      return;
    }
    batch(() => {
      choosing.set(false);
      spent.set(!accepted(answer));
      if (answer.unavailable) {
        phase.set("unavailable");
        text.set(`${answer.title}. ${answer.whatToDo}`);
        return;
      }
      result.set(answer);
    });
    if (answer.unavailable) return;
    if (accepted(answer)) {
      ctx.answered(answer, title);
      ctx.close();
    } else if (answer.kind === "notSent") {
      // Nothing was sent. The list may be old: read it again, so that a new choice uses a new number. The person
      // chooses. `result` keeps Rust's words for why nothing was sent, and `load` never clears them, so they still
      // show under the new list.
      void load();
    }
  }

  return {
    subject: subject as () => Subject | null,
    targets: targets as () => ColumnTarget[],
    column: column as () => ColumnTarget | null,
    phase: phase as () => ColumnPhase,
    list: list as () => AllowedChanges | null,
    text: text as () => string | null,
    result: result as () => WriteAnswer | null,
    choosing: choosing as () => boolean,
    spent: spent as () => boolean,
    open,
    closed,
    /** Closes the menu. */
    close: () => ctx.close(),
    back,
    chooseColumn,
    choose,
    /** Reads the list again (the "Read again" button after a failed read). It sends nothing. */
    reload() {
      if (untracked(column) !== null) void load();
    },
  };
}

export type ColumnMenu = ReturnType<typeof createColumnMenu>;
