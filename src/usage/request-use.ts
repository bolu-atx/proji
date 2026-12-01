// The numbers of the request light (story 6.5). Rust counts, decides the light and writes every word (`ext/jira/src/usage.rs`). This
// only asks for them again: the call reads memory, sends nothing and answers at once.

import { cleanup, effect, signal, untracked } from "nsh";
import type { RequestUse } from "jira";

import type { SessionLike } from "../issues/issues-state";

/** How often the numbers are read, in milliseconds. A warning stays for at least a minute, so none is missed. */
export const READ_EVERY = 2000;

export function createRequestUse(session: () => SessionLike | null): () => RequestUse | null {
  const shown = signal<RequestUse | null>(null);
  const read = () => {
    const now = untracked(session)?.requestUse() ?? null;
    // `name` holds every word and number, so the same name is the same picture: nothing is drawn again.
    if (now?.name !== untracked(shown)?.name || now?.level !== untracked(shown)?.level) shown.set(now);
  };
  // At once when the session opens, not at the next turn of the timer.
  effect(() => {
    session();
    read();
  });
  const timer = setInterval(read, READ_EVERY);
  cleanup(() => clearInterval(timer));
  return shown;
}
