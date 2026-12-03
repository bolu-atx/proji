// The assignee menu (`a`, story 8.2): "Assign to me", "Unassign" and a search of people, one page at a time. Rust owns the
// search, the labels (two people with one name get a mark), who is active, and every word.
//
// Rules, each with a test (`assignee.test.tsx`):
// - The menu is opened for ONE issue ID and keeps it.
// - A late answer, and an answer that Rust calls `stale`, is dropped. Answers are matched by a request number AND by the
//   issue and the query text that they are for.
// - While a search loads, the old people are removed from the list: nothing that was found for the old text can be chosen for
//   the new text. "Load more" appends one page, from `nextStart`, and only if the text did not change meanwhile.
// - A person who is not active (`selectable` false) cannot be chosen. A choice is sent once.
// - Only a `done` answer closes the menu. After any other answer the menu offers no more choices (`OPEN_AGAIN`). A real site shows Rust's words and
//   offers nothing.

import { batch, signal, untracked } from "nsh";
import type { PersonRow, WriteAnswer } from "jira";

import { about, accepted, answeredLate, failure, type MenuContext, NOT_OPEN, type Subject, unknownAnswer, unknownResult } from "./menu-context";
import type { ChangesSession } from "./session";

/** The fixed rows that come before the people. */
export const ME = "me";
export const NOBODY = "nobody";

/** Makes the state of the assignee menu. */
export function createAssigneeMenu(ctx: MenuContext) {
  const subject = signal<Subject | null>(null);
  const query = signal("");
  const people = signal<readonly PersonRow[]>([]);
  const hasMore = signal(false);
  const nextStart = signal(0);
  const loading = signal(false);
  const text = signal<string | null>(null);
  const unavailable = signal(false);
  const result = signal<WriteAnswer | null>(null);
  const choosing = signal(false);
  let seq = 0; // counts opens, searches and pages: a late search answer is dropped
  let opening = 0; // counts opens and closes only: typing during a send never makes its answer late

  async function search(id: string, wanted: string, startAt: number) {
    const session = ctx.session();
    if (session === null) {
      text.set(NOT_OPEN);
      return;
    }
    const mine = ++seq;
    batch(() => {
      loading.set(true);
      if (startAt === 0) {
        // The people of the old text are gone at once: none of them can be chosen for the new text.
        people.set([]);
        hasMore.set(false);
        nextStart.set(0);
      }
      text.set(null);
    });
    try {
      const page = await session.searchPeople(id, wanted, startAt);
      if (mine !== seq || untracked(subject)?.id !== id || page.issueId !== id || page.query !== wanted) return; // late: a newer ask, a closed menu
      if (page.stale) {
        // Rust began a newer search for this issue (another window). This answer has no people. Nothing is shown from it.
        loading.set(false);
        return;
      }
      batch(() => {
        people.set(startAt === 0 ? page.people : [...untracked(people), ...page.people]);
        hasMore.set(page.hasMore);
        nextStart.set(page.nextStart);
        text.set(page.text ?? null);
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

  function open(target: Subject) {
    seq++;
    opening++;
    batch(() => {
      subject.set(target);
      query.set("");
      people.set([]);
      hasMore.set(false);
      nextStart.set(0);
      loading.set(false);
      text.set(null);
      unavailable.set(false);
      result.set(null);
      choosing.set(false);
    });
    const here = ctx.session()?.changesAvailable();
    if (here !== undefined && !here.available) {
      batch(() => {
        unavailable.set(true);
        text.set(here.text ?? null);
      });
      return;
    }
    // If this fails, Rust uses what is shown at the choice, and still compares that with Jira.
    ctx.session()?.assigneeMenuOpened(target.id).catch(() => {});
    void search(target.id, "", 0);
  }

  function closed() {
    seq++;
    opening++;
    batch(() => {
      subject.set(null);
      people.set([]);
      loading.set(false);
      result.set(null);
      choosing.set(false);
    });
  }

  /** `who` is the person the change asks for, for the toast. */
  async function send(who: string, run: (session: ChangesSession, id: string) => Promise<WriteAnswer>) {
    const target = untracked(subject);
    if (target === null || untracked(choosing) || untracked(unavailable) || untracked(result) !== null) return; // see `OPEN_AGAIN`
    const session = ctx.session();
    if (session === null) {
      text.set(NOT_OPEN); // nothing was sent
      return;
    }
    choosing.set(true);
    const title = about(target.key, who);
    const mine = opening;
    let answer: WriteAnswer;
    try {
      answer = await run(session, target.id);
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
    people: people as () => readonly PersonRow[],
    hasMore: hasMore as () => boolean,
    loading: loading as () => boolean,
    text: text as () => string | null,
    unavailable: unavailable as () => boolean,
    result: result as () => WriteAnswer | null,
    choosing: choosing as () => boolean,
    open,
    closed,
    /** The person typed. */
    setQuery(next: string) {
      const target = untracked(subject);
      if (target === null || next === untracked(query) || untracked(unavailable)) return;
      query.set(next);
      void search(target.id, next, 0);
    },
    /** Loads the next page of the same text. */
    more() {
      const target = untracked(subject);
      if (target === null || !untracked(hasMore) || untracked(loading) || untracked(unavailable)) return;
      void search(target.id, untracked(query), untracked(nextStart));
    },
    /** Reads the first page again (after a failure). */
    again() {
      const target = untracked(subject);
      if (target !== null && !untracked(unavailable)) void search(target.id, untracked(query), 0);
    },
    chooseMe: () => send("You", (session, id) => session.assignToMe(id)),
    chooseNobody: () => send("Unassigned", (session, id) => session.unassignIssue(id)),
    /** Chooses a person of the list. Only an active person of the page that is on screen, and never while a search loads. */
    choosePerson(accountId: string) {
      const row = untracked(people).find((one) => one.accountId === accountId);
      if (row === undefined || !row.selectable || untracked(loading)) return Promise.resolve();
      return send(row.label, (session, id) => session.assignIssue(id, accountId));
    },
  };
}

export type AssigneeMenu = ReturnType<typeof createAssigneeMenu>;
