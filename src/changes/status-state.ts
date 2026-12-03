// The status menu (`s`, story 8.1). Rust owns the list, every rule and every word: which change can be chosen, why one
// cannot, and which need Jira. This file keeps the order of the calls.
//
// Rules, each with a test (`status.test.tsx`):
// - The menu is opened for ONE issue ID and keeps it. The list carries a number (`list`): a choice sends that number and
//   the change ID of the row that was chosen, never a row by position.
// - Loading, a failed read and "not available" are states, not an empty menu. A real site shows Rust's words and offers
//   nothing (`changesAvailable()` says it before any call).
// - A choice is sent once: a second press while it runs is ignored. Rust answers `notSent` for an old list: the menu says so in
//   Rust's words and loads the list again. It NEVER sends another choice by itself.
// - Only an accepted answer (`done`, or `queued`) closes the menu. Any other answer stays on screen in Rust's words.

import { batch, signal, untracked } from "nsh";
import type { AllowedChanges, WriteAnswer } from "jira";

import { about, accepted, answeredLate, failure, type MenuContext, NOT_OPEN, type Subject, unknownResult } from "./menu-context";

export type StatusPhase = "loading" | "ready" | "failed" | "unavailable";

/** Makes the state of the status menu. */
export function createStatusMenu(ctx: MenuContext) {
  const subject = signal<Subject | null>(null);
  const phase = signal<StatusPhase>("loading");
  const list = signal<AllowedChanges | null>(null);
  const text = signal<string | null>(null);
  const result = signal<WriteAnswer | null>(null);
  const choosing = signal(false);
  const spent = signal(false); // a send did not end `done`: see `OPEN_AGAIN`
  let seq = 0; // counts opens and reads: a late answer is dropped
  let choice = 0; // counts choices, opens and closes: only the newest choice may turn `choosing` off

  async function load(id: string) {
    const session = ctx.session();
    if (session === null) {
      batch(() => {
        phase.set("failed");
        text.set(NOT_OPEN);
      });
      return;
    }
    const mine = ++seq;
    phase.set("loading");
    try {
      const answer = await session.allowedStatusChanges(id);
      if (mine !== seq || untracked(subject)?.id !== id || answer.issueId !== id) return; // another list, issue or a closed menu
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

  function open(target: Subject) {
    seq++;
    choice++;
    batch(() => {
      subject.set(target);
      list.set(null);
      text.set(null);
      result.set(null);
      choosing.set(false);
      spent.set(false);
      phase.set("loading");
    });
    const here = ctx.session()?.changesAvailable();
    if (here !== undefined && !here.available) {
      batch(() => {
        phase.set("unavailable");
        text.set(here.text ?? null);
      });
      return;
    }
    void load(target.id);
  }

  function closed() {
    seq++;
    choice++;
    batch(() => {
      subject.set(null);
      list.set(null);
      result.set(null);
      choosing.set(false);
    });
  }

  async function choose(changeId: string) {
    const session = ctx.session();
    const now = untracked(list);
    const target = untracked(subject);
    if (session === null || now === null || target === null || untracked(choosing) || untracked(phase) !== "ready") return;
    const row = now.changes.find((one) => one.id === changeId);
    if (row === undefined || untracked(spent)) return;
    if (row.openInJira) {
      ctx.openInJira(target.key);
      return;
    }
    if (!row.canChoose) return;
    choosing.set(true);
    const title = about(target.key, row.toName);
    const mine = seq;
    const own = ++choice;
    let answer: WriteAnswer;
    try {
      answer = await session.changeStatus(target.id, now.list, changeId);
    } catch (error) {
      if (own === choice) choosing.set(false);
      if (own === choice) spent.set(true); // it may have been sent, also when a reload took the list's place
      if (mine === seq) {
        batch(() => {
          text.set(unknownResult(error));
          phase.set("failed");
        });
      } else ctx.say(unknownResult(error), { title, sticky: true });
      return;
    }
    // The menu may have closed meanwhile, or another read (a reload) took its place. The change is real: the views
    // read again, and the notice says it. A reload must never leave every choice disabled, and a late answer of a closed
    // menu must never let a second press through in the menu that is open now.
    if (mine !== seq) {
      if (own === choice) {
        choosing.set(false);
        spent.set(!accepted(answer));
      }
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
      void load(target.id);
    }
  }

  return {
    subject: subject as () => Subject | null,
    phase: phase as () => StatusPhase,
    list: list as () => AllowedChanges | null,
    text: text as () => string | null,
    result: result as () => WriteAnswer | null,
    choosing: choosing as () => boolean,
    spent: spent as () => boolean,
    open,
    closed,
    choose,
    /** Reads the list again (the "Load again" button after a failed read). It sends nothing. */
    reload() {
      const target = untracked(subject);
      if (target !== null) void load(target.id);
    },
  };
}

export type StatusMenu = ReturnType<typeof createStatusMenu>;
