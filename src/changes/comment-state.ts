// The comment editor (`c`, story 8.3): plain text, several lines, a draft that Rust keeps, and a post. Rust owns the draft, the
// edit-number rule, the checks before a post, and every word. This file keeps the ORDER of the calls, which is the hard part.
// The text of a comment is never logged, never put in Storage, an action name, an error or a tooltip: it lives in `Editor.text`
// and goes only to `saveDraft`. A call that fails shows Rust's words and keeps the text on screen.
//
// ONE EDITOR OBJECT FOR EACH OPEN EDITOR. Every open makes a new `Editor`, and every async step works only on the object that
// started it: a late read, a late save, a late answer and a late question of A never touch B. Only the object on screen
// (`current`) may change what is drawn, show a question or close the editor. A question goes with its own object: if that
// editor is closed or replaced, the question is dropped as a NO and nothing is sent.
//
// Rules, each with a test (`comment.test.ts`):
// - OPEN. The editor opens for ONE issue ID and keeps it. The person cannot edit until `readDraft` answered, and the read
//   waits until every save for that issue has finished (also after a close and a reopen). A read that failed shows the problem
//   and a "Try again" button, and NEVER lets the editor save: an unread draft is never overwritten by empty text.
// - EDIT NUMBERS only grow, for each issue, for the whole session. A save that Rust calls `stale` moves the counter up to Rust's number.
// - SAVES go out one at a time, in order, for each issue (`queues`), after a short pause in typing, when the editor closes, when
//   the issue or the view changes (`flush`), when the window closes, and before a post. A save of an unchanged text sends nothing.
// - POST. The text is LOCKED from the press until the final answer, also while a question is open: the input is readonly, `setText`
//   does nothing and no autosave runs. Order: lock, stop the timer, save the newest text and wait for it, then post. Only one post
//   runs at a time, for any issue. The answer goes to the question's own object; when it is for another editor or none, only the
//   general result path (`ctx.answered`) hears it. `question` is Rust's typed field: no word is ever compared, and a yes sets the
//   flag of that one question only. The editor is cleared only by a `done` answer, and only if the text was not edited after it was sent.
// - STALE. When Rust says `stale` (another copy of the app saved a newer draft), every automatic save in that editor stops:
//   the timer, close, view switch, quit and before a post. Nothing is posted. The person can read the saved draft again, or keep
//   this text by saving it with a number above Rust's (an explicit choice). Typing still works. Esc: the first press says the
//   text is not saved, the second closes.
// - ESC closes the editor and keeps the draft. If the last save failed, the first Esc says so and the second closes anyway.

import { batch, signal, untracked } from "nsh";
import type { DraftSaved, WriteAnswer } from "jira";

import { about, answeredLate, failure, type MenuContext, NOT_OPEN, sentence, type Subject, unknownAnswer } from "./menu-context";

/** How long the person must stop typing before the draft is saved. */
export const SAVE_PAUSE_MS = 700;

export type DraftPhase = "loading" | "posting" | "ready" | "failed";

/** A question that needs a yes before a post. The words are Rust's, the kind is Rust's typed `question`. */
export interface Question {
  kind: "unchecked" | "repost";
  title: string;
  whatToDo: string;
}

/** One open editor, and all of its numbers. Nothing outside this object may read or write them. */
interface Editor {
  id: string;
  key: string;
  /** The text of THIS editor. Rust has the text whose number is `savedVersion`. */
  text: string;
  version: number;
  savedVersion: number;
  /** The newest edit number used or seen for the issue (Rust's rule: it only grows). */
  counter: number;
  /** The answers given to THIS post. A yes is never kept for the next one. */
  attempt: { unchecked: boolean; repost: boolean };
  /** From the press on Post until the final answer, the question included. */
  posting: boolean;
  /** Rust said a newer draft is saved: no automatic save at all until the person chooses. */
  stale: boolean;
  /** This object is no longer the open editor (closed or replaced). It draws nothing. */
  closed: boolean;
  /** Counts reads: a late read of an older one is dropped. */
  readNo: number;
}

/** The one post that runs, with the object that started it. */
interface PostRun {
  editor: Editor;
  /** True while Rust is working on it: the editor may be closed, and the post goes on. */
  inFlight: boolean;
}

/** What an editor says while any post runs: fixed text, never a comment's. */
export const POST_BUSY = "A comment is being posted. Wait for its answer before posting another.";

export function createComposer(ctx: MenuContext) {
  const subject = signal<Subject | null>(null);
  const phase = signal<DraftPhase>("loading");
  const readProblem = signal<string | null>(null);
  const text = signal("");
  const saveProblem = signal<string | null>(null);
  const unsaved = signal(false);
  const saving = signal(false);
  const question = signal<Question | null>(null);
  const result = signal<WriteAnswer | null>(null);
  const notAvailable = signal<string | null>(null);
  const closeBlocked = signal(false);
  /** The text cannot be changed: a post of this editor runs, or its question is open. */
  const locked = signal(false);
  /** The fixed sentence while any post runs (or waits for its question), else null. */
  const postBusy = signal<string | null>(null);
  /** Rust said `stale`: no automatic save in that editor until the person chooses. */
  const stale = signal(false);

  let current: Editor | null = null;
  const kept = new Map<string, number>(); // the newest edit number of each issue, for the whole session
  const queues = new Map<string, Promise<unknown>>(); // the saves of each issue, one at a time, in order
  let timer: ReturnType<typeof setTimeout> | undefined;
  let postRun: PostRun | null = null;

  const isCurrent = (editor: Editor) => current === editor;

  /** Draws only for the object on screen. */
  function markUnsaved(editor: Editor) {
    if (isCurrent(editor)) unsaved.set(editor.version !== editor.savedVersion);
  }

  /** One save, if the text changed since the last saved one. Gives true if Rust has the newest text. Never rejects. */
  async function saveOnce(editor: Editor): Promise<boolean> {
    const session = ctx.session();
    if (editor.stale || session === null) return editor.version === editor.savedVersion;
    if (editor.version === editor.savedVersion) return true;
    const sent = editor.version;
    const body = editor.text;
    const no = ++editor.counter;
    kept.set(editor.id, editor.counter);
    if (isCurrent(editor)) saving.set(true);
    try {
      const saved: DraftSaved = await session.saveDraft(editor.id, body, no);
      if (saved.saved) {
        editor.savedVersion = Math.max(editor.savedVersion, sent);
        if (isCurrent(editor)) batch(() => {
          saveProblem.set(null);
          markUnsaved(editor);
        });
        return true;
      }
      // Not saved: `stale` (a newer edit is saved), `tooLong`, or a problem. Rust's words show and the text stays.
      editor.counter = Math.max(editor.counter, saved.editNo);
      kept.set(editor.id, editor.counter);
      if (saved.stale) editor.stale = true;
      if (isCurrent(editor)) batch(() => {
        stale.set(editor.stale);
        saveProblem.set(saved.text ?? fallbackProblem(saved));
      });
      return false;
    } catch (error) {
      if (isCurrent(editor)) saveProblem.set(failure(error));
      return false;
    } finally {
      if (isCurrent(editor)) saving.set(false);
    }
  }

  /** Puts a save at the end of the issue's line: saves go out one at a time and in order. */
  function enqueue(editor: Editor, work: () => Promise<boolean>): Promise<boolean> {
    const before = queues.get(editor.id) ?? Promise.resolve();
    const run = before.then(work, work);
    queues.set(
      editor.id,
      run.then(
        () => undefined,
        () => undefined,
      ),
    );
    return run;
  }

  /** Saves until Rust has the newest text, also edits made while a save ran. False: some save did not work, or Rust is newer. */
  async function settle(editor: Editor): Promise<boolean> {
    if (isCurrent(editor)) clearTimeout(timer);
    for (;;) {
      if (editor.stale) return false; // no automatic save at all: the person chooses
      const at = editor.version;
      if (!(await enqueue(editor, () => saveOnce(editor)))) return false;
      if (at === editor.version) return true;
    }
  }

  async function load(editor: Editor) {
    const session = ctx.session();
    if (session === null) {
      if (isCurrent(editor)) batch(() => {
        phase.set("failed");
        readProblem.set(NOT_OPEN);
      });
      return;
    }
    const mine = ++editor.readNo;
    try {
      // A read waits for every save of this issue, also one from an editor that was closed and this one that replaced it.
      await (queues.get(editor.id) ?? Promise.resolve());
      if (editor.closed || !isCurrent(editor) || editor.readNo !== mine) return;
      const draft = await session.readDraft(editor.id);
      if (editor.closed || !isCurrent(editor) || editor.readNo !== mine || draft.issueId !== editor.id) return;
      if (draft.problem !== null && draft.problem !== undefined) {
        batch(() => {
          phase.set("failed");
          readProblem.set(draft.problem ?? "");
        });
        return;
      }
      batch(() => {
        editor.text = draft.text;
        editor.counter = Math.max(draft.editNo, kept.get(editor.id) ?? 0);
        kept.set(editor.id, editor.counter);
        editor.version = 0;
        editor.savedVersion = 0;
        editor.stale = false;
        text.set(draft.text);
        stale.set(false);
        saveProblem.set(null);
        markUnsaved(editor);
        readProblem.set(null);
        phase.set("ready");
      });
    } catch (error) {
      if (editor.closed || !isCurrent(editor) || editor.readNo !== mine) return;
      batch(() => {
        phase.set("failed");
        readProblem.set(failure(error));
      });
    }
  }

  function open(target: Subject) {
    const running = postRun !== null && postRun.editor.id === target.id ? postRun : null;
    if (current !== null) {
      current.closed = true; // replaced: its question is a NO, and it draws nothing more
      if (postRun !== null && postRun.editor === current && !postRun.inFlight) endPost();
    }
    const editor: Editor = {
      id: target.id,
      key: target.key,
      text: "",
      version: 0,
      savedVersion: 0,
      counter: kept.get(target.id) ?? 0,
      attempt: { unchecked: false, repost: false },
      posting: running !== null,
      stale: false,
      closed: false,
      readNo: 0,
    };
    current = editor;
    clearTimeout(timer);
    batch(() => {
      subject.set(target);
      phase.set(running === null ? "loading" : "posting");
      readProblem.set(null);
      text.set("");
      saveProblem.set(null);
      unsaved.set(false);
      saving.set(false);
      question.set(null);
      result.set(null);
      closeBlocked.set(false);
      stale.set(false);
      locked.set(running !== null);
      const here = ctx.session()?.changesAvailable();
      notAvailable.set(here !== undefined && !here.available ? (here.text ?? "Posting is not available.") : null);
    });
    // A post of this issue still runs: the editor waits for its answer, then reads the draft again from Rust.
    if (running === null) void load(editor);
  }

  /** The end of the run of `editor`, however it ended and also if its editor is closed: another post can start, its editor (if it is on
   * screen) unlocks, and a reopened editor of the same issue, which waited, reads the draft again from Rust. Never sends. */
  function runEnded(editor: Editor) {
    postRun = null;
    editor.posting = false;
    postBusy.set(null);
    if (isCurrent(editor)) {
      batch(() => {
        question.set(null);
        locked.set(false);
      });
      return;
    }
    const again = current;
    if (again !== null && again.id === editor.id && untracked(phase) === "posting") {
      again.posting = false;
      batch(() => {
        locked.set(false);
        phase.set("loading");
      });
      void load(again);
    }
  }

  /** Drops the post that was waiting for its question (a NO), or that could not start. Never sends. */
  function endPost() {
    if (postRun !== null) runEnded(postRun.editor);
  }

  /** Gives one answer to its own object. Only the object on screen draws; any other answer only tells the window. */
  function answerArrived(editor: Editor, answer: WriteAnswer, sentVersion: number) {
    const title = about(editor.key, "Comment");
    // The editor that was reopened for this issue while its post ran waits for exactly this answer: it also shows a refusal, so a post that
    // sent nothing is never silent. It is not the question's object, so it never gets a question, and `done` needs no words (the draft is gone).
    const waiting = !isCurrent(editor) && current !== null && current.id === editor.id && untracked(phase) === "posting";
    runEnded(editor);
    const mine = isCurrent(editor);
    if (answer.unavailable) {
      if (mine) batch(() => {
        notAvailable.set(`${answer.title}. ${answer.whatToDo}`);
        result.set(answer);
      });
      if (mine) ctx.answered(answer, title);
      else answeredLate(ctx, answer, title);
      return;
    }
    if (answer.kind === "needsConfirmation" && answer.question !== null && answer.question !== undefined) {
      // A question belongs to its own object. If that editor is gone, it is a NO and nothing is sent.
      if (mine && untracked(phase) === "ready") {
        editor.posting = true;
        postRun = { editor, inFlight: false };
        batch(() => {
          result.set(null);
          locked.set(true);
          postBusy.set(POST_BUSY);
          question.set({ kind: answer.question as "unchecked" | "repost", title: answer.title, whatToDo: answer.whatToDo });
        });
        return;
      }
      answeredLate(ctx, answer, title);
      return;
    }
    if (answer.kind === "queued") {
      // Story 8.10: saved, and sent in the background. The text is NOT cleared here: an empty save
      // would be a newer draft, and the queued post would then refuse to send. Rust deletes the
      // draft after Done; the editor reads the draft from Rust each time it opens.
      if (mine) result.set(answer);
      ctx.answered(answer, title);
      if (mine && untracked(phase) === "ready" && sentVersion === editor.version) ctx.close();
      return;
    }
    if (answer.kind === "done") {
      if (mine) {
        if (sentVersion === editor.version) {
          // Posted, and not edited since: the editor is empty. Rust deleted the draft, so its numbers start again at 0 there. Ours keep growing.
          batch(() => {
            editor.text = "";
            editor.version++;
            editor.savedVersion = editor.version;
            text.set("");
            result.set(answer);
            markUnsaved(editor);
          });
        } else {
          result.set(answer);
          schedule(editor); // edited after the send: the new text is a new draft, saved as usual
        }
      }
      ctx.answered(answer, title);
      if (mine && untracked(phase) === "ready" && sentVersion === editor.version - 1) ctx.close();
      return;
    }
    if (mine) batch(() => {
      result.set(answer);
      markUnsaved(editor);
    });
    else if (waiting) result.set(answer);
    if (mine || waiting) ctx.answered(answer, title);
    else answeredLate(ctx, answer, title); // no editor shows it
  }

  async function send(editor: Editor) {
    const session = ctx.session();
    if (session === null) return endPost();
    // The newest text must be saved first. The text is locked, so it cannot change while this runs.
    if (!(await settle(editor))) return endPost(); // Rust's words are in `saveProblem`. Nothing was posted.
    if (postRun === null || postRun.editor !== editor) return; // the editor closed: nothing more is sent
    if (editor.stale) return endPost();
    const sentVersion = editor.version;
    postRun.inFlight = true;
    let answer: WriteAnswer;
    try {
      answer = await session.postComment(editor.id, editor.attempt.unchecked, editor.attempt.repost);
    } catch (error) {
      if (postRun !== null && postRun.editor === editor) {
        // The error may come after the request was sent: the result is not known.
        const unknown = unknownAnswer(editor.id, error);
        runEnded(editor);
        if (isCurrent(editor)) result.set(unknown);
        else ctx.say(sentence(unknown), { title: about(editor.key, "Comment"), sticky: true });
        ctx.answered(unknown);
      }
      return;
    }
    if (postRun === null || postRun.editor !== editor) {
      // The editor was replaced between the answer and here: the answer still goes to the general path.
      answeredLate(ctx, answer, about(editor.key, "Comment"));
      return;
    }
    answerArrived(editor, answer, sentVersion);
  }

  function schedule(editor: Editor) {
    clearTimeout(timer);
    if (editor.stale) return; // no automatic save until the person chooses
    timer = setTimeout(() => void settle(editor), SAVE_PAUSE_MS);
  }

  function closed() {
    clearTimeout(timer);
    const editor = current;
    current = null;
    batch(() => {
      subject.set(null);
      question.set(null);
      closeBlocked.set(false);
      locked.set(false);
    });
    if (editor === null) return;
    editor.closed = true;
    // A question that is still open is a NO: the post ends here and nothing more is sent.
    if (postRun !== null && postRun.editor === editor && !postRun.inFlight) endPost();
  }

  /** The words for a save that failed without any from Rust. */
  function fallbackProblem(saved: DraftSaved): string {
    return saved.tooLong ? "The comment is too long." : "The draft could not be saved.";
  }

  /** Saves this editor's text as an explicit choice after `stale`: with a number above Rust's. */
  async function keepThisText() {
    const editor = current;
    if (editor === null || !editor.stale) return;
    editor.stale = false;
    batch(() => {
      stale.set(false);
      saveProblem.set(null);
    });
    if (!(await settle(editor)) && isCurrent(editor)) stale.set(editor.stale);
  }

  return {
    subject: subject as () => Subject | null,
    phase: phase as () => DraftPhase,
    readProblem: readProblem as () => string | null,
    text: text as () => string,
    saveProblem: saveProblem as () => string | null,
    unsaved: unsaved as () => boolean,
    saving: saving as () => boolean,
    question: question as () => Question | null,
    result: result as () => WriteAnswer | null,
    notAvailable: notAvailable as () => string | null,
    closeBlocked: closeBlocked as () => boolean,
    locked: locked as () => boolean,
    postBusy: postBusy as () => string | null,
    stale: stale as () => boolean,
    open,
    closed,
    /** The person typed. Only a loaded, unlocked editor takes text, and a `stale` one keeps it on screen without saving. */
    setText(next: string) {
      const editor = current;
      if (editor === null || untracked(phase) !== "ready" || editor.posting || next === editor.text) return;
      batch(() => {
        editor.text = next;
        editor.version++;
        text.set(next);
        markUnsaved(editor);
        closeBlocked.set(false);
      });
      if (!editor.stale) schedule(editor);
    },
    /** Saves the newest text now (the issue or the view changes, the window closes). Gives true if Rust has it. */
    flush: () => (current === null ? Promise.resolve(true) : settle(current)),
    /** Reads the draft again after a failed read. */
    retryRead() {
      const editor = current;
      if (editor === null || untracked(phase) !== "failed") return;
      phase.set("loading");
      void load(editor);
    },
    /** Saves the text again after a failed save (the "Save again" button). */
    saveAgain: () => (current === null ? Promise.resolve(true) : settle(current)),
    /** Posts. A second press while any post runs does nothing. */
    post() {
      const editor = current;
      if (editor === null || postRun !== null || editor.posting) return;
      if (untracked(phase) !== "ready" || untracked(question) !== null || untracked(notAvailable) !== null) return;
      if (editor.text.trim() === "") return;
      editor.posting = true;
      editor.attempt = { unchecked: false, repost: false };
      postRun = { editor, inFlight: false };
      batch(() => {
        locked.set(true);
        postBusy.set(POST_BUSY);
        result.set(null);
      });
      clearTimeout(timer);
      void send(editor);
    },
    /** Whether a post can start now. */
    canPost: () => phase() === "ready" && postBusy() === null && question() === null && notAvailable() === null && text().trim() !== "",
    /** The yes to the open question: for THIS post only. */
    confirm() {
      const now = untracked(question);
      const editor = current;
      if (now === null || editor === null || postRun === null || postRun.editor !== editor) return;
      if (now.kind === "unchecked") editor.attempt = { ...editor.attempt, unchecked: true };
      else editor.attempt = { ...editor.attempt, repost: true };
      question.set(null);
      void send(editor);
    },
    /** The no: nothing is sent. The editor and the text stay, unlocked. */
    cancelQuestion() {
      if (untracked(question) === null) return;
      endPost();
    },
    /** "Use the saved draft": reads it again and replaces the text on screen. */
    useSavedDraft() {
      const editor = current;
      if (editor === null) return;
      // `stale` stays on until the read worked (`load` clears it): after a failed read, nothing may save the old text.
      phase.set("loading");
      void load(editor);
    },
    /** "Keep this text": saves it with a number above Rust's, as an explicit choice. */
    keepThisText,
    /** Esc: saves, then closes. If the save failed or Rust is newer, the first Esc says so and the second closes. */
    async requestClose() {
      if (untracked(question) !== null) return endPost(); // Esc is a NO to the question; the editor stays open
      if (untracked(closeBlocked)) return ctx.close();
      const editor = current;
      if (editor !== null && untracked(phase) === "ready" && !editor.posting && !(await settle(editor))) {
        if (isCurrent(editor)) batch(() => {
          closeBlocked.set(true);
          stale.set(editor.stale);
        });
        return;
      }
      ctx.close();
    },
  };
}

export type Composer = ReturnType<typeof createComposer>;
