// Who decides when the person asks to close the window (story 8.10). The window owns it (`app-window.tsx`), because the window does not
// close by itself. Its content can put ONE guard in the way. A guard gets the way to close, and must call it or show a question.
//
// With no guard (onboarding, the start, content that is gone) and with a guard that throws, the window closes at once. Nothing
// may ever keep a person from closing it.

/** Asked when the person wants to close the window. */
export type CloseGuard = (close: () => void) => void;

/** Puts a guard in the way. The result takes that guard away again, and never a newer one. */
export type GuardClose = (guard: CloseGuard) => () => void;

/** Makes the guard of one window. `close` closes it. */
export function createCloseGuard(close: () => void) {
  let current: CloseGuard | null = null;
  const guardClose: GuardClose = (guard) => {
    current = guard;
    return () => {
      if (current === guard) current = null;
    };
  };
  return {
    guardClose,
    /** The person asked to close the window. */
    asked() {
      if (current === null) return close();
      try {
        current(close);
      } catch {
        close();
      }
    },
  };
}
