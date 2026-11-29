// The comment editor (`c`, story 8.3): plain text, several lines, a draft that Rust keeps, and a post. Rust owns the draft, the
// edit-number rule, the checks before a post, and every word. This file keeps the ORDER of the calls, which is the hard part.
// The text of a comment is never logged, never put in Storage, an action name, an error or a tooltip: it lives in `text` and goes only
// to `saveDraft`. A call that fails shows Rust's words and keeps the text on screen.
//
// Rules, each with a test (`comment.test.tsx`):
// - OPEN. The editor opens for ONE issue ID and keeps it. The person cannot edit until `readDraft` answered. A read that failed
//   shows the problem and a "Try again" button, and NEVER lets the editor save: an unread draft is never overwritten by empty text.
// - EDIT NUMBERS only grow. The first save uses the loaded number plus 1, and each save uses the next one. The newest number used
//   is kept for each issue for the whole session, so a draft that was posted and DELETED (Rust then reads it back as 0 and starts
//   again at 0) still gets numbers that grow: `max(loaded, kept)`. A save that Rust calls `stale` moves the counter up to Rust's number.
// - SAVES go out one at a time, in order (`chain`), after a short pause in typing, when the editor closes, when the issue or
//   the view changes (`flush`), when the window closes, and before a post. A save of an unchanged text sends nothing.
// - POST only after the newest text is saved (`settle` waits, also for edits made while it saves). If a save fails, is `stale` or `tooLong`,
//   nothing is posted. A second press while a post runs is ignored (`posting`). `needsConfirmation` asks in words: a yes counts for ONE
//   post, is never kept (`attempt`), and `acceptUnchecked` and `acceptRepost` are two different questions that are only sent when
//   the person accepted that one. The editor is cleared only by a `done` answer, and only if the text was not edited after it was sent.
// - ESC closes the editor and keeps the draft. If the last save failed, the first Esc says so and the second closes anyway.

import { batch, signal, untracked } from "nsh";
import type { WriteAnswer } from "jira";

import { failure, type MenuContext, NOT_OPEN, type Subject } from "./menu-context";

/** How long the person must stop typing before the draft is saved. */
export const SAVE_PAUSE_MS = 700;

export type DraftPhase = "loading" | "ready" | "failed";

/** A question that needs a yes before a post. The words are Rust's. */
export interface Question {
  kind: "unchecked" | "repost";
  title: string;
  whatToDo: string;
}

/** Makes the state of the comment editor. `unclearComment` says whether the issue has a comment change that is unclear (Rust's
 * `readChanges`): that is what makes a refused post the "post again" question. */
export function createComposer(ctx: MenuContext, extra: { unclearComment: (issueId: string) => Promise<boolean> }) {
  const subject = signal<Subject | null>(null);
  const phase = signal<DraftPhase>("loading");
  const readProblem = signal<string | null>(null);
  const text = signal("");
  const saveProblem = signal<string | null>(null);
  const unsaved = signal(false);
  const saving = signal(false);
  const posting = signal(false);
  const question = signal<Question | null>(null);
  const result = signal<WriteAnswer | null>(null);
  const notAvailable = signal<string | null>(null);
  const closeBlocked = signal(false);

  let seq = 0; // counts opens and reads: a late read is dropped
  let issue: string | null = null;
  let version = 0; // grows with each change of the text
  let savedVersion = 0; // the version whose text Rust has
  let counter = 0; // the newest edit number used or seen
  const kept = new Map<string, number>(); // the newest edit number of each issue, for the whole session
  let timer: ReturnType<typeof setTimeout> | undefined;
  let chain: Promise<unknown> = Promise.resolve();
  /** One post, with the answers to its questions. A yes is never kept for the next post. */
  let attempt = { unchecked: false, repost: false };

  const markUnsaved = () => unsaved.set(version !== savedVersion);

  /** One save, if the text changed since the last saved one. Gives true if Rust has the newest text. Never rejects. */
  async function saveOnce(id: string): Promise<boolean> {
    const session = ctx.session();
    if (id !== issue || session === null || untracked(phase) !== "ready") return id === issue && version === savedVersion;
    if (version === savedVersion) return true;
    const sent = version;
    const body = untracked(text);
    const no = ++counter;
    kept.set(id, counter);
    saving.set(true);
    try {
      const saved = await session.saveDraft(id, body, no);
      if (saved.saved) {
        batch(() => {
          savedVersion = Math.max(savedVersion, sent);
          saveProblem.set(null);
          markUnsaved();
        });
        return true;
      }
      // Not saved: `stale` (a newer edit is saved), `tooLong`, or a problem. Rust's words show and the text stays.
      counter = Math.max(counter, saved.editNo);
      kept.set(id, counter);
      saveProblem.set(saved.text ?? "The draft could not be saved.");
      return false;
    } catch (error) {
      saveProblem.set(failure(error));
      return false;
    } finally {
      saving.set(false);
    }
  }

  /** Puts a save at the end of the line: saves go out one at a time and in order. */
  function enqueue(id: string): Promise<boolean> {
    const run = chain.then(
      () => saveOnce(id),
      () => saveOnce(id),
    );
    chain = run;
    return run;
  }

  /** Saves until Rust has the newest text, also edits made while a save ran. False: some save did not work. */
  async function settle(): Promise<boolean> {
    clearTimeout(timer);
    const id = issue;
    if (id === null || untracked(phase) !== "ready") return true; // nothing was loaded: nothing to save, and nothing may be overwritten
    for (;;) {
      const at = version;
      if (!(await enqueue(id))) return false;
      if (at === version) return true;
    }
  }

  async function load(mine: number, id: string) {
    const session = ctx.session();
    if (session === null) {
      batch(() => {
        phase.set("failed");
        readProblem.set(NOT_OPEN);
      });
      return;
    }
    try {
      const draft = await session.readDraft(id);
      if (mine !== seq || issue !== id || draft.issueId !== id) return;
      if (draft.problem !== null && draft.problem !== undefined) {
        batch(() => {
          phase.set("failed");
          readProblem.set(draft.problem ?? "");
        });
        return;
      }
      batch(() => {
        text.set(draft.text);
        counter = Math.max(draft.editNo, kept.get(id) ?? 0);
        version = 0;
        savedVersion = 0;
        markUnsaved();
        readProblem.set(null);
        phase.set("ready");
      });
    } catch (error) {
      if (mine !== seq || issue !== id) return;
      batch(() => {
        phase.set("failed");
        readProblem.set(failure(error));
      });
    }
  }

  function open(target: Subject) {
    // A post of this issue still runs (the editor was closed meanwhile): show it as it is.
    if (untracked(posting) && issue === target.id) {
      subject.set(target);
      return;
    }
    const mine = ++seq;
    clearTimeout(timer);
    issue = target.id;
    version = 0;
    savedVersion = 0;
    attempt = { unchecked: false, repost: false };
    batch(() => {
      subject.set(target);
      phase.set("loading");
      readProblem.set(null);
      text.set("");
      saveProblem.set(null);
      markUnsaved();
      saving.set(false);
      posting.set(false);
      question.set(null);
      result.set(null);
      closeBlocked.set(false);
      // The editor says BEFORE anything is typed that posting is not available, when it is not.
      const here = ctx.session()?.changesAvailable();
      notAvailable.set(here !== undefined && !here.available ? (here.text ?? "Posting is not available.") : null);
    });
    void load(mine, target.id);
  }

  function ended() {
    attempt = { unchecked: false, repost: false };
    posting.set(false);
  }

  async function send(id: string) {
    const session = ctx.session();
    if (session === null || id !== issue) return ended();
    // The newest text must be saved first. Edits made while it saves are saved too.
    if (!(await settle())) return ended(); // Rust's words are in `saveProblem`. Nothing was posted.
    const sentVersion = version;
    let answer: WriteAnswer;
    try {
      answer = await session.postComment(id, attempt.unchecked, attempt.repost);
    } catch (error) {
      batch(() => {
        result.set(null);
        saveProblem.set(failure(error));
        ended();
      });
      return;
    }
    if (answer.unavailable) {
      batch(() => {
        notAvailable.set(`${answer.title}. ${answer.whatToDo}`);
        result.set(answer);
        ended();
      });
      return;
    }
    if (answer.kind === "done") {
      const same = sentVersion === version;
      batch(() => {
        result.set(answer);
        if (same) {
          // Posted, and not edited since: the editor is empty. Rust deleted the draft, so its numbers start again at 0 there. Ours keep growing.
          text.set("");
          version++;
          savedVersion = version;
          markUnsaved();
        }
        ended();
      });
      ctx.answered(answer);
      if (same) ctx.close();
      else schedule(); // edited after the send: the new text is a new draft, saved as usual
      return;
    }
    if (answer.kind === "needsConfirmation") {
      batch(() => {
        result.set(null);
        question.set({ kind: "unchecked", title: answer.title, whatToDo: answer.whatToDo });
      });
      return; // `posting` stays on: the person answers the question
    }
    if (answer.kind === "notSent" && !attempt.repost && (await extra.unclearComment(id))) {
      batch(() => {
        result.set(null);
        question.set({ kind: "repost", title: answer.title, whatToDo: answer.whatToDo });
      });
      return;
    }
    batch(() => {
      result.set(answer);
      ended();
    });
  }

  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(() => void settle(), SAVE_PAUSE_MS);
  }

  function cancelQuestion() {
    if (untracked(question) === null) return;
    batch(() => {
      question.set(null);
      ended();
    });
  }

  function closed() {
    clearTimeout(timer);
    seq++;
    batch(() => {
      subject.set(null);
      question.set(null);
      closeBlocked.set(false);
    });
    // A post that runs keeps its state until it ends, so that its answer can still clear a text that was not edited.
    if (!untracked(posting)) issue = null;
  }

  return {
    subject: subject as () => Subject | null,
    phase: phase as () => DraftPhase,
    readProblem: readProblem as () => string | null,
    text: text as () => string,
    saveProblem: saveProblem as () => string | null,
    unsaved: unsaved as () => boolean,
    saving: saving as () => boolean,
    posting: posting as () => boolean,
    question: question as () => Question | null,
    result: result as () => WriteAnswer | null,
    notAvailable: notAvailable as () => string | null,
    closeBlocked: closeBlocked as () => boolean,
    open,
    closed,
    /** The person typed. Only a loaded editor takes text. */
    setText(next: string) {
      if (untracked(phase) !== "ready" || next === untracked(text)) return;
      batch(() => {
        text.set(next);
        version++;
        markUnsaved();
        closeBlocked.set(false);
      });
      schedule();
    },
    /** Saves the newest text now (the issue or the view changes, the window closes). Gives true if Rust has it. */
    flush: () => settle(),
    /** Reads the draft again after a failed read. */
    retryRead() {
      const id = issue;
      if (id === null || untracked(phase) !== "failed") return;
      phase.set("loading");
      void load(++seq, id);
    },
    /** Saves the text again after a failed save (the "Save again" button). */
    saveAgain: () => void settle(),
    /** Posts. A second press while it runs does nothing. */
    post() {
      const id = issue;
      if (id === null || untracked(posting) || untracked(phase) !== "ready" || untracked(question) !== null || untracked(notAvailable) !== null) return;
      if (untracked(text).trim() === "") return;
      posting.set(true);
      result.set(null);
      attempt = { unchecked: false, repost: false };
      void send(id);
    },
    /** Whether a post can start now. */
    canPost: () => phase() === "ready" && !posting() && question() === null && notAvailable() === null && text().trim() !== "",
    /** The yes to the open question: for THIS post only. */
    confirm() {
      const now = untracked(question);
      const id = issue;
      if (now === null || id === null) return;
      if (now.kind === "unchecked") attempt = { ...attempt, unchecked: true };
      else attempt = { ...attempt, repost: true };
      question.set(null);
      void send(id);
    },
    /** The no: nothing is sent. The editor and the text stay. */
    cancelQuestion,
    /** Esc: saves, then closes. If the save failed, the first Esc says so and the second closes. */
    async requestClose() {
      if (untracked(question) !== null) return cancelQuestion();
      if (untracked(closeBlocked)) return ctx.close();
      if (untracked(phase) === "ready" && !untracked(posting) && !(await settle())) {
        closeBlocked.set(true);
        return;
      }
      ctx.close();
    },
  };
}

export type Composer = ReturnType<typeof createComposer>;
