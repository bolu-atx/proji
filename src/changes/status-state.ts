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
// - Only a `done` answer closes the menu. Any other answer stays on screen in Rust's words.

import { batch, signal, untracked } from "nsh";
import type { AllowedChanges, WriteAnswer } from "jira";

import { failure, type MenuContext, NOT_OPEN, type Subject } from "./menu-context";

export type StatusPhase = "loading" | "ready" | "failed" | "unavailable";

/** Makes the state of the status menu. */
export function createStatusMenu(ctx: MenuContext) {
  const subject = signal<Subject | null>(null);
  const phase = signal<StatusPhase>("loading");
  const list = signal<AllowedChanges | null>(null);
  const text = signal<string | null>(null);
  const result = signal<WriteAnswer | null>(null);
  const choosing = signal(false);
  let seq = 0; // counts opens and reads: a late answer is dropped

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
    batch(() => {
      subject.set(target);
      list.set(null);
      text.set(null);
      result.set(null);
      choosing.set(false);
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
    if (row === undefined) return;
    if (row.openInJira) {
      ctx.openInJira(target.key);
      return;
    }
    if (!row.canChoose) return;
    choosing.set(true);
    const mine = seq;
    let answer: WriteAnswer;
    try {
      answer = await session.changeStatus(target.id, now.list, changeId);
    } catch (error) {
      if (mine === seq) {
        batch(() => {
          choosing.set(false);
          text.set(failure(error));
          phase.set("failed");
        });
      }
      return;
    }
    // The menu may have closed meanwhile. The change is real: the views read again, and the notice says it.
    if (mine !== seq) {
      ctx.answered(answer);
      return;
    }
    batch(() => {
      choosing.set(false);
      if (answer.unavailable) {
        phase.set("unavailable");
        text.set(`${answer.title}. ${answer.whatToDo}`);
        return;
      }
      result.set(answer);
    });
    if (answer.unavailable) return;
    if (answer.kind === "done") {
      ctx.answered(answer);
      ctx.close();
    } else if (answer.kind === "notSent") {
      // Nothing was sent. The list may be old: read it again, so that a new choice uses a new number. The person chooses.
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
