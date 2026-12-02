// The ONE question before proji quits, or before its window closes, while changes wait or are being sent (story 8.10). Closing the
// window closes the session too, so it loses the same changes. Rust decides if the question is needed and writes the words.
//
// While anything listens to NSH's `quitRequest`, the Quit item and Cmd+Q do NOT quit: the app must call `Application.quit()`. In the
// same way, the window does not close by itself (`closeOnPress={false}` in `src/start/app-window.tsx`). So every path here ends in the
// quit, in the close, or in a question that is on screen. No session, or a check that fails, goes on: nothing may ever
// keep a person from quitting or from closing the window.
//
// Before each quit or close, Rust's queue is stopped, so that no change goes out while the draft is still being saved. The window is
// shown for each request that has a question, because it can be minimized.

import { computed, signal, untracked } from "nsh";
import type { QuitQuestion } from "jira";

import type { Layer } from "../shortcuts/action";
import type { ChangesSession } from "./session";

/** What the person asked for. */
export type Leaving = "quit" | "close";

/** The open question. */
export interface LeaveQuestion {
  leaving: Leaving;
  title: string;
  text: string;
}

/** What the question needs from the window. */
export interface QuitOptions {
  session: () => Pick<ChangesSession, "quitQuestion" | "stopQueue"> | null;
  /** Quits now (`Application.quit()`). The draft is still saved: that is the `quit` listener's work. */
  quit: () => void;
  /** Closes the window now. The draft is still saved: that is the cleanup of its content. */
  closeWindow: () => void;
  /** The person does not quit (`Application.cancelQuitRequest()`). */
  keep: () => void;
  /** Brings the window to the front, also a minimized one. */
  show: () => void;
}

const wordsFor = (leaving: Leaving, found: QuitQuestion): LeaveQuestion =>
  leaving === "quit" ? { leaving, title: found.title, text: found.text } : { leaving, title: found.closeTitle, text: found.closeText };

/** Makes the state of the question. */
export function createQuit(options: QuitOptions) {
  const question = signal<LeaveQuestion | null>(null);
  /** Rust's words of the open question, for both ways to leave. */
  let found: QuitQuestion | null = null;

  const ask = (): QuitQuestion | null => {
    try {
      return untracked(options.session)?.quitQuestion() ?? null;
    } catch {
      return null;
    }
  };
  const leave = (leaving: Leaving) => {
    question.set(null);
    try {
      untracked(options.session)?.stopQueue();
    } catch {
      // Nothing may keep a person here. Closing the session stops the queue too.
    }
    if (leaving === "quit") options.quit();
    else options.closeWindow();
  };
  /** Shows the window with the question. If that fails, nobody can answer it, so this goes on. */
  const show = (leaving: Leaving) => {
    try {
      options.show();
    } catch {
      leave(leaving);
    }
  };
  function requested(leaving: Leaving) {
    const open = untracked(question);
    if (open !== null) {
      // One question at a time. A quit is more than a close, so it takes the place of that question. A close never replaces a quit.
      if (leaving === "quit" && open.leaving === "close" && found !== null) question.set(wordsFor("quit", found));
      return show(leaving === "quit" ? "quit" : open.leaving);
    }
    found = ask();
    if (found === null) return leave(leaving);
    question.set(wordsFor(leaving, found));
    show(leaving);
  }

  return {
    question: question as () => LeaveQuestion | null,
    /** While the question is open, no action key works below it. Esc stays. */
    layer: computed<Layer | null>(() => (question() === null ? null : { id: "quit", allow: ["changes.escape"], exclusive: true })),
    /** The person asked to quit. Asking again keeps the question that is open. */
    requested: () => requested("quit"),
    /** The person asked to close the window: its close button, the Close item or Cmd+W. */
    closeRequested: () => requested("close"),
    /** The yes: quits or closes the window, as the question says. */
    leaveNow() {
      const open = untracked(question);
      if (open !== null) leave(open.leaving);
    },
    keepOpen() {
      const open = untracked(question);
      if (open === null) return;
      question.set(null);
      if (open.leaving === "quit") options.keep();
    },
  };
}

/** The state of the question. */
export type Quit = ReturnType<typeof createQuit>;
