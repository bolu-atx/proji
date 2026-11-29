// Key sequences such as `g i`. NSH has none, so a sequence adds temporary bindings. NSH runs the
// newest binding that can fire, so a temporary binding wins over the normal one of the same key.
// The bindings go away when the sequence ends. See docs/shortcuts.md, "Sequences".

import { keymap, signal } from "nsh";

import type { Action } from "./action";
import { KEY_NAMES as ALL_KEYS, pressesFocus, RESERVED } from "./keystroke";

/** The next key must come within this time, in milliseconds. */
export const SEQUENCE_TIMEOUT_MS = 1500;

/** What an open sequence waits for. The hint bar shows it. */
export interface Pending {
  /** The keystroke that started it. */
  readonly first: string;
  /** The keystrokes that can come next, and what each runs. */
  readonly next: readonly { readonly keystroke: string; readonly action: Action }[];
}

/** An app Cmd action: while a sequence is open it must end the sequence and then run. */
export interface OwnKey {
  readonly keystroke: string;
  readonly action: Action;
}

// Escape has its own binding below.
const KEY_NAMES = ALL_KEYS.filter((key) => key !== "escape");
// A plain Space or Return press the focused control. Other bindings give way to it, unless the
// binding says `forFocus`.
const PRESS_KEYS = ["space", "enter"];
// NSH rejects the `RESERVED` keystrokes, so they cannot cancel through a binding. A focus or
// lifecycle change must end the sequence.
// Every set of modifiers that includes `mod`, in the canonical order of `parseKey`.
const MOD_PREFIXES = ["mod", "mod+ctrl", "mod+alt", "mod+shift", "mod+ctrl+alt", "mod+ctrl+shift", "mod+alt+shift", "mod+ctrl+alt+shift"];

/** The keystrokes that are never the right next key, as one table: `keystroke` to nothing. */
function wrongKeys(forPress: boolean): string[] {
  return KEY_NAMES.filter((k) => PRESS_KEYS.includes(k) === forPress).flatMap((k) => [k, `shift+${k}`]);
}

/** Starts and ends sequences. `run` runs the action that finishes one. */
export function createSequence(run: (action: Action) => void) {
  const pending = signal<Pending | null>(null);
  let stops: (() => void)[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;

  /** Ends an open sequence: removes its bindings and the timer. */
  function cancel() {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    for (const stop of stops) stop();
    stops = [];
    pending.set(null);
  }

  /** Opens a sequence that `first` started. `second` maps the next keystroke to its action. */
  function start(first: string, second: ReadonlyMap<string, Action>, own: readonly OwnKey[]) {
    cancel();
    // A wrong key ends the sequence and does nothing else: letters, digits, arrows and the rest.
    // The temporary bindings beat a focused `Tree`'s typeahead only with `overFocused`.
    const fixed = { overFocused: true, when: "notEditing" as const };
    stops.push(keymap.bind(Object.fromEntries(wrongKeys(false).map((k) => [k, () => cancel()])), fixed));
    stops.push(keymap.bind(Object.fromEntries(wrongKeys(true).map((k) => [k, () => cancel()])), { ...fixed, forFocus: true }));
    // A Cmd shortcut ends the sequence. `passThrough` hands the key to macOS, NOT to an older
    // binding of the app: the app's own Cmd actions end the sequence and run themselves, below.
    const ownKeys = new Set(own.map((o) => o.keystroke));
    const mods: Record<string, () => void> = {};
    for (const prefix of MOD_PREFIXES) {
      for (const key of ALL_KEYS) {
        const keystroke = `${prefix}+${key}`;
        if (!RESERVED.has(keystroke) && !ownKeys.has(keystroke)) mods[keystroke] = () => cancel();
      }
    }
    stops.push(keymap.bind(mods, { overFocused: true, passThrough: true }));
    for (const { keystroke, action } of own) {
      stops.push(keymap.bind(keystroke, () => { cancel(); run(action); }, { overFocused: true }));
    }
    stops.push(keymap.bind("escape", () => cancel(), fixed));
    // The keys that finish the sequence come last, so they win.
    for (const [keystroke, action] of second) {
      stops.push(keymap.bind(keystroke, () => { cancel(); run(action); }, { ...fixed, ...(pressesFocus(keystroke) ? { forFocus: true } : {}) }));
    }
    pending.set({ first, next: [...second].map(([keystroke, action]) => ({ keystroke, action })) });
    timer = setTimeout(cancel, SEQUENCE_TIMEOUT_MS);
  }

  return { pending: () => pending(), start, cancel };
}
