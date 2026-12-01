// The question before proji quits while changes wait or are being sent (story 8.10). Rust decides if it is needed and
// writes the words.
//
// While anything listens to NSH's `quitRequest`, the Quit item and Cmd+Q do NOT quit: the app must call
// `Application.quit()`. So every path here ends in a quit or in a question that is on screen. No session, or a
// check that fails, quits: nothing may ever keep a person from quitting.
//
// Before each quit, Rust's queue is stopped, so that no change goes out while the draft is still being saved. The window is shown for
// each request that has a question, because it can be minimized.

import { computed, signal, untracked } from "nsh";
import type { QuitQuestion } from "jira";

import type { Layer } from "../shortcuts/action";
import type { ChangesSession } from "./session";

/** What the question needs from the window. */
export interface QuitOptions {
  session: () => Pick<ChangesSession, "quitQuestion" | "stopQueue"> | null;
  /** Quits now (`Application.quit()`). The draft is still saved: that is the `quit` listener's work. */
  quit: () => void;
  /** The person stays (`Application.cancelQuitRequest()`). */
  keep: () => void;
  /** Brings the window to the front, also a minimized one. */
  show: () => void;
}

/** Makes the state of the question. */
export function createQuit(options: QuitOptions) {
  const question = signal<QuitQuestion | null>(null);
  const ask = (): QuitQuestion | null => {
    try {
      return untracked(options.session)?.quitQuestion() ?? null;
    } catch {
      return null;
    }
  };
  const leave = () => {
    try {
      untracked(options.session)?.stopQueue();
    } catch {
      // Nothing may keep a person from quitting. Closing the session stops the queue too.
    }
    options.quit();
  };
  /** Shows the window with the question. If that fails, nobody can answer it, so this quits. */
  const show = () => {
    try {
      options.show();
    } catch {
      question.set(null);
      leave();
    }
  };
  return {
    question: question as () => QuitQuestion | null,
    /** While the question is open, no action key works below it. Esc keeps proji open. */
    layer: computed<Layer | null>(() => (question() === null ? null : { id: "quit", allow: ["changes.escape"], exclusive: true })),
    /** The person asked to quit. Asking again keeps the question that is open. */
    requested() {
      if (untracked(question) !== null) return show();
      const found = ask();
      if (found === null) return leave();
      question.set(found);
      show();
    },
    quitNow() {
      if (untracked(question) === null) return;
      question.set(null);
      leave();
    },
    keepOpen() {
      if (untracked(question) === null) return;
      question.set(null);
      options.keep();
    },
  };
}

/** The state of the question. */
export type Quit = ReturnType<typeof createQuit>;
