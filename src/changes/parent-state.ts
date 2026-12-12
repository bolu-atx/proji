// The parent menu (`p`, story 8.12): "No parent" and the saved issues one level above the issue, with a search. Choosing a row sets, moves or clears
// the parent of ONE issue. Rust owns the rows, their order and words, which issues can be a parent, why a subtask cannot, and the send.
//
// Rules, each with a test (`parent.test.ts`):
// - The menu is opened for ONE issue ID and keeps it.
// - A late answer is dropped. While a search loads, the old rows are removed from the list, so Return cannot hit a row that is no longer in its place.
// - A choice is sent once, and only for a row that is on screen and is not the parent now.
// - `blocked` (a subtask, a level that is not known) shows Rust's words and offers nothing.
// - Only an accepted answer closes the menu. After any other answer the menu offers no more choices (`OPEN_AGAIN`). A real site shows Rust's words and
//   offers nothing.

import { batch, signal, untracked } from "nsh";
import type { ParentRow, WriteAnswer } from "jira";

import { about, accepted, answeredLate, failure, type MenuContext, NOT_OPEN, type Subject, unknownAnswer, unknownResult } from "./menu-context";

/** The ID of a row in the list: the parent's issue ID, or `none` for "No parent". */
export const rowId = (row: ParentRow): string => row.parentId ?? "none";

/** Makes the state of the parent menu. */
export function createParentMenu(ctx: MenuContext) {
  const subject = signal<Subject | null>(null);
  const query = signal("");
  const rows = signal<readonly ParentRow[]>([]);
  const more = signal(false);
  const blocked = signal<string | null>(null);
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
      text.set(null);
    });
    try {
      const found = await session.parentChoices(id, wanted);
      if (mine !== seq || untracked(subject)?.id !== id || found.issueId !== id || found.query !== wanted) return; // late: a newer ask, a closed menu
      batch(() => {
        rows.set(found.rows);
        more.set(found.more);
        blocked.set(found.blocked ?? null);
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
      blocked.set(null);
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

  /** Sends the change that the row says. `id` is the row's ID (`rowId`). */
  async function choose(id: string) {
    const target = untracked(subject);
    const row = untracked(rows).find((one) => rowId(one) === id);
    if (target === null || row === undefined || row.current || untracked(choosing) || untracked(loading) || untracked(unavailable) || untracked(blocked) !== null || untracked(result) !== null) return; // see `OPEN_AGAIN`
    const session = ctx.session();
    if (session === null) {
      text.set(NOT_OPEN); // nothing was sent
      return;
    }
    choosing.set(true);
    const parentId = row.parentId ?? null;
    const title = about(target.key, parentId === null ? "No parent" : `Parent ${row.key}`);
    const mine = opening;
    let answer: WriteAnswer;
    try {
      answer = await session.changeParent(target.id, parentId);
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
    rows: rows as () => readonly ParentRow[],
    more: more as () => boolean,
    blocked: blocked as () => string | null,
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
      if (target === null || next === untracked(query) || untracked(unavailable) || untracked(blocked) !== null) return;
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

export type ParentMenu = ReturnType<typeof createParentMenu>;
