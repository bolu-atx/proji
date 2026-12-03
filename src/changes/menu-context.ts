// What the three change screens (status, assignee, comment) get from the one controller (`changes-state.ts`).
// A screen never knows which view is on screen: it gets the ID of the issue it was opened for, and keeps that ID
// until it closes. A selection that changes later, a sync or a view switch never moves a change to another issue.

import type { WriteAnswer } from "jira";

import type { ToastOptions } from "../toasts/toast-state";
import type { ChangesSession } from "./session";

/** The issue a screen was opened for. The ID never changes while the screen is open. */
export interface Subject {
  id: string;
  key: string;
}

/** What the controller gives each screen. */
export interface MenuContext {
  /** The window's session, or `null` while it is not open. */
  session: () => ChangesSession | null;
  /** Closes the screen. */
  close: () => void;
  /** Opens the issue in Jira (the screen's "Open in Jira" row). */
  openInJira: (key: string) => void;
  /** A change was made, or its answer came after the screen closed: read the views again, say it. `about` names the issue
   * and the change (`about()`), the title of its toast. */
  answered: (answer: WriteAnswer, about?: string) => void;
  /** Says a short sentence in a toast (Rust's words). */
  say: (text: string, options?: ToastOptions) => void;
}

/** The sentence when no session is open. The same words as the list's. */
export const NOT_OPEN = "The saved issues are not open.";

/** Said in a menu whose send did not end `done`. Its highlight goes back to the first row, which is another change than the one that was tried: so
 * the menu offers no more choices, and a second Return can never send something else. */
export const OPEN_AGAIN = "To choose again, close this menu and open it again.";

/** A rejected call, as words. Rust's sentence for a failure never holds comment text. */
export const failure = (error: unknown): string => (error instanceof Error ? error.message : String(error));

/** Rust's title and what to do, as one sentence for a status line. */
export const sentence = (answer: Pick<WriteAnswer, "title" | "whatToDo">): string => `${answer.title.replace(/\.$/, "")}. ${answer.whatToDo}`;

/** A thrown error from a call that sends. It may come after the request was sent, so the result is not known. */
export const unknownResult = (error: unknown): string => `${failure(error)}. The result is not known: the request may have reached Jira, and proji will not send it again.`;

/** The same, as an answer that a screen can show. It is never `notSent`: the request may have been sent. */
export const unknownAnswer = (issueId: string, error: unknown): WriteAnswer => ({
  kind: "unclear",
  issueId,
  title: "The request did not finish",
  whatToDo: unknownResult(error),
  screenName: "The request did not finish. The result is not known",
  unavailable: false,
  question: null,
  localId: null,
});

/** Rust took the change: it is made, or it is queued and goes out by itself (story 8.10). A menu then closes, and waits for nothing. */
export const accepted = (answer: Pick<WriteAnswer, "kind">): boolean => answer.kind === "done" || answer.kind === "queued";

/** The title of a change's toast: the issue key, and what the change asks for (Rust's names: a status, a person, a label). */
export const about = (key: string, what: string): string => `${key} → ${what}`;

/** An answer that came after its menu closed, so no screen shows it: every kind is said. A toast for an answer that is not
 * accepted stays until it is dismissed. An unclear change stays open, so the words say where it is (`changes.list`). */
export function answeredLate(ctx: Pick<MenuContext, "answered" | "say">, answer: WriteAnswer, title?: string) {
  ctx.answered(answer, title); // it says an accepted answer
  if (accepted(answer)) return;
  ctx.say(answer.kind === "unclear" ? `${sentence(answer)} “Show the open changes” has this change.` : sentence(answer), { title, sticky: true });
}
