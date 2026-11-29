// How a control of `src/ui/` ends an open sequence when it takes the focus. NSH has no event for
// every focus change, so each shared control calls `controlFocused` from its own `onFocusIn`. The
// controls call it, not feature code. `bindShortcuts` says which sequence to end.

let cancel: (() => void) | null = null;

/** Sets the function that ends the open sequence, and gives back one that forgets it. Only
 * `bindShortcuts` calls this. */
export function setSequenceCanceller(fn: () => void): () => void {
  cancel = fn;
  return () => {
    if (cancel === fn) cancel = null;
  };
}

/** A control took the focus: ends an open sequence. */
export function controlFocused() {
  cancel?.();
}
