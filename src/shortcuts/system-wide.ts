// The keys that work from any app (story 6.9): an action with `systemWide` gives its key to macOS (`GlobalShortcut`), not to
// `keymap`, so it runs also while another app is in front. A press runs the action whatever pane or layer is open, if it is
// enabled. The keys follow the list and the keys a person chose: a change gives back the old key and takes the new one.
// macOS (or another app) can refuse a key: `refused` names those actions, and the Shortcuts tab says so.

import { effect, signal, untracked } from "nsh";
import { GlobalShortcut } from "nsh/desktop";

import type { Action } from "./action";

/** Where the keys go. `MAC_KEYS` is macOS; tests give a stand-in. */
export interface SystemKeys {
  /** Takes `key` and calls `onPress` at each press. Resolves `false` when the system refuses it. */
  register(key: string, onPress: () => void): Promise<boolean>;
  /** Gives `key` back. */
  unregister(key: string): void;
}

/** macOS's global keys. */
export const MAC_KEYS: SystemKeys = {
  register: (key, onPress) => GlobalShortcut.register(key, onPress),
  unregister: (key) => GlobalShortcut.unregister(key),
};

/** Registers the system-wide keys of `actions` while the calling component lives. `run` runs a pressed action (it checks
 * `enabled`). Returns the IDs of the actions whose key the system refused. */
export function bindSystemWide(actions: () => readonly Action[], run: (action: Action) => void, keys: SystemKeys): () => ReadonlySet<string> {
  const refused = signal<ReadonlySet<string>>(new Set());
  const refuse = (id: string) => refused.set(new Set([...untracked(refused), id]));

  effect(() => {
    const list = actions().filter((action) => action.systemWide === true && action.keys.length > 0);
    refused.set(new Set());
    let live = true;
    const held: string[] = [];
    // Only the list is tracked: what `register` reads must not run this again.
    untracked(() => list.forEach(take));
    function take(action: Action) {
      const key = action.keys[0];
      keys.register(key, () => run(action)).then(
        (ok) => {
          if (!ok) {
            if (live) refuse(action.id);
          } else if (live) held.push(key);
          else keys.unregister(key); // the keys changed while macOS answered
        },
        () => {
          if (live) refuse(action.id);
        },
      );
    }
    return () => {
      live = false;
      held.forEach((key) => keys.unregister(key));
    };
  });

  return refused;
}
