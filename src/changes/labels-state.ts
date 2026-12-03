// The label menu (`l`, story 8.5): the labels of one issue and the other saved labels, with a search. Choosing a row adds or removes THAT ONE label.
// Rust owns the rows, their order and words, the rules for a new label, and the send.
//
// Rules, each with a test (`labels.test.ts`):
// - The menu is opened for ONE issue ID and keeps it.
// - A late answer is dropped. While a search loads, the old rows are removed from the list: nothing that was found for the old text can be chosen for
//   the new text, and Return cannot hit a row that is no longer in its place.
// - A choice is sent once, and only for a row that is on screen. It sends what the row says: add, or remove.
// - Only a `done` answer closes the menu. After any other answer the menu offers no more choices (`OPEN_AGAIN`). A real site shows Rust's words and
//   offers nothing.

import { batch, signal, untracked } from "nsh";
import type { LabelRow, WriteAnswer } from "jira";

import { about, accepted, answeredLate, failure, type MenuContext, NOT_OPEN, type Subject, unknownAnswer, unknownResult } from "./menu-context";

/** Makes the state of the label menu. */
export function createLabelsMenu(ctx: MenuContext) {
  const subject = signal<Subject | null>(null);
  const query = signal("");
  const rows = signal<readonly LabelRow[]>([]);
  const more = signal(false);
  const newProblem = signal<string | null>(null);
  const loading = signal(false);
  const text = signal<string | null>(null);
  const unavailable = signal(false);
  const result = signal<WriteAnswer | null>(null);
  const choosing = signal(false);
  let seq = 0; // counts opens and searches: a late search answer is dropped
  let opening = 0; // counts opens and closes only: typing during a send never makes its answer late

  async function search(id: string, wanted: string) {
    const session = ctx.session();
    if (session === null) {
      text.set(NOT_OPEN);
      return;
    }
    const mine = ++seq;
    batch(() => {
      loading.set(true);
      rows.set([]);
      more.set(false);
      newProblem.set(null);
      text.set(null);
    });
    try {
      const found = await session.labelChoices(id, wanted);
      if (mine !== seq || untracked(subject)?.id !== id || found.issueId !== id || found.query !== wanted) return; // late: a newer ask, a closed menu
      batch(() => {
        rows.set(found.rows);
        more.set(found.more);
        newProblem.set(found.newProblem ?? null);
        text.set(found.text ?? null);
        loading.set(false);
      });
    } catch (error) {
      if (mine !== seq) return;
      batch(() => {
        text.set(failure(error));
        loading.set(false);
      });
    }
  }

  function reset(target: Subject | null) {
    seq++;
    opening++;
    batch(() => {
      subject.set(target);
      query.set("");
      rows.set([]);
      more.set(false);
      newProblem.set(null);
      loading.set(false);
      text.set(null);
      unavailable.set(false);
      result.set(null);
      choosing.set(false);
    });
  }

  function open(target: Subject) {
    reset(target);
    const here = ctx.session()?.changesAvailable();
    if (here !== undefined && !here.available) {
      batch(() => {
        unavailable.set(true);
        text.set(here.text ?? null);
      });
      return;
    }
    void search(target.id, "");
  }

  /** Sends the change that the row says. */
  async function choose(label: string) {
    const target = untracked(subject);
    const row = untracked(rows).find((one) => one.label === label);
    if (target === null || row === undefined || untracked(choosing) || untracked(loading) || untracked(unavailable) || untracked(result) !== null) return; // see `OPEN_AGAIN`
    const session = ctx.session();
    if (session === null) {
      text.set(NOT_OPEN); // nothing was sent
      return;
    }
    choosing.set(true);
    const title = about(target.key, `${row.on ? "Remove" : "Add"} ${row.label}`);
    const mine = opening;
    let answer: WriteAnswer;
    try {
      answer = await session.changeLabel(target.id, row.label, !row.on);
    } catch (error) {
      if (mine === opening) {
        batch(() => {
          choosing.set(false);
          result.set(unknownAnswer(target.id, error)); // not `text`: the next search clears that
        });
      } else ctx.say(unknownResult(error), { title, sticky: true });
      return;
    }
    if (mine !== opening) {
      answeredLate(ctx, answer, title);
      return;
    }
    batch(() => {
      choosing.set(false);
      if (answer.unavailable) {
        unavailable.set(true);
        text.set(`${answer.title}. ${answer.whatToDo}`);
      } else result.set(answer);
    });
    if (!answer.unavailable && accepted(answer)) {
      ctx.answered(answer, title);
      ctx.close();
    }
  }

  return {
    subject: subject as () => Subject | null,
    query: query as () => string,
    rows: rows as () => readonly LabelRow[],
    more: more as () => boolean,
    newProblem: newProblem as () => string | null,
    loading: loading as () => boolean,
    text: text as () => string | null,
    unavailable: unavailable as () => boolean,
    result: result as () => WriteAnswer | null,
    choosing: choosing as () => boolean,
    open,
    closed: () => reset(null),
    /** The person typed. */
    setQuery(next: string) {
      const target = untracked(subject);
      if (target === null || next === untracked(query) || untracked(unavailable)) return;
      query.set(next);
      void search(target.id, next);
    },
    /** Reads the rows again (after a failure). */
    again() {
      const target = untracked(subject);
      if (target !== null && !untracked(unavailable)) void search(target.id, untracked(query));
    },
    choose,
  };
}

export type LabelsMenu = ReturnType<typeof createLabelsMenu>;
