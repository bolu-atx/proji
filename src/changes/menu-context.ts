// What the three change screens (status, assignee, comment) get from the one controller (`changes-state.ts`).
// A screen never knows which view is on screen: it gets the ID of the issue it was opened for, and keeps that ID
// until it closes. A selection that changes later, a sync or a view switch never moves a change to another issue.

import type { WriteAnswer } from "jira";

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
  /** A change was made, or its answer came after the screen closed: read the views again, say it. */
  answered: (answer: WriteAnswer) => void;
  /** Says a short sentence in the window's notice (Rust's words). */
  say: (text: string) => void;
}

/** The sentence when no session is open. The same words as the list's. */
export const NOT_OPEN = "The saved issues are not open.";

/** A rejected call, as words. Rust's sentence for a failure never holds comment text. */
export const failure = (error: unknown): string => (error instanceof Error ? error.message : String(error));

/** Rust's title and what to do, as one sentence for a status line. */
export const sentence = (answer: Pick<WriteAnswer, "title" | "whatToDo">): string => `${answer.title.replace(/\.$/, "")}. ${answer.whatToDo}`;
