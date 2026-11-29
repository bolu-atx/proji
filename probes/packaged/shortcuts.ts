// Every key binding of the probe is in this file. Nothing else calls
// `keymap.bind`, and no view captures keys.
//
// Sequences: `g` binds temporary keys for what may come next. NSH runs the
// newest binding that can fire, so a temporary binding wins over the normal
// action of the same key. The bindings are removed when the sequence ends.

import { cleanup, effect, keymap, signal, untracked } from "nsh";

/** The second key must come within this time. */
export const SEQUENCE_TIMEOUT_MS = 1500;

const LETTERS = "abcdefghijklmnopqrstuvwxyz".split("");
const DIGITS = "0123456789".split("");
const PUNCTUATION = ["minus", "plus", "[", "]", "\\", ";", "'", ",", ".", "/", "`"];
const SPECIAL = ["space", "enter", "tab", "backspace", "delete", "up", "down", "left", "right", "home", "end", "pageup", "pagedown"];
const PLAIN_KEYS = [...LETTERS, ...DIGITS, ...PUNCTUATION, ...SPECIAL];

// NSH rejects these (found by binding every combination in a headless run):
// macOS keeps Cmd+H, Cmd+M, Cmd+Q and Cmd+Option+H. They cannot cancel a
// sequence through a binding. Focus or lifecycle changes must do it.
const REJECTED_WITH_MOD = new Set(["mod+h", "mod+m", "mod+q", "mod+alt+h"]);
// The probe binds these itself, and their handlers end the sequence.
const OWN_MOD_KEYS = new Set(["mod+k"]);
const MOD_PREFIXES = ["mod", "mod+shift", "mod+alt"];
// A plain Space or Return presses the focused control and other bindings give
// way to it, unless the binding says `forFocus`.
const PRESS_KEYS = new Set(["space", "enter"]);

export interface Shortcuts {
  /** What the last shortcut did, as text. */
  lastAction: () => string;
  /** Whether a `g` sequence is waiting for its second key. */
  sequenceOpen: () => boolean;
  /** Ends an open sequence. Call it when focus moves or a layer opens. */
  cancelSequence: (reason: string) => void;
}

/** Binds all keys while the calling component lives. */
export function bindShortcuts(openDialog: () => void, dialogOpen: () => boolean): Shortcuts {
  const lastAction = signal("none");
  const sequenceOpen = signal(false);
  let removeTemporary: (() => void)[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;

  function endSequence() {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    for (const remove of removeTemporary) remove();
    removeTemporary = [];
    sequenceOpen.set(false);
  }

  function cancelSequence(reason: string) {
    if (!untracked(sequenceOpen)) return;
    endSequence();
    lastAction.set(`sequence cancelled: ${reason}`);
  }

  function startSequence() {
    endSequence();
    sequenceOpen.set(true);
    lastAction.set("sequence g open");
    const wrong = (e: { keystroke: string }) => cancelSequence(`wrong key ${e.keystroke}`);
    // Wrong keys end the sequence and do nothing else, letters or not.
    for (const key of PLAIN_KEYS) {
      const options = PRESS_KEYS.has(key) ? { forFocus: true } : undefined;
      removeTemporary.push(keymap.bind(key, wrong, options));
      removeTemporary.push(keymap.bind(`shift+${key}`, wrong, options));
    }
    // A Cmd shortcut ends the sequence. `passThrough` lets the key go on to the
    // platform, NOT to an older binding of the app: the app's own Cmd handlers
    // must end the sequence themselves, as Cmd+K does below.
    for (const prefix of MOD_PREFIXES) {
      for (const key of PLAIN_KEYS) {
        const stroke = `${prefix}+${key}`;
        if (REJECTED_WITH_MOD.has(stroke) || OWN_MOD_KEYS.has(stroke)) continue;
        removeTemporary.push(keymap.bind(stroke, (e) => cancelSequence(`Cmd key ${e.keystroke}`), { passThrough: true }));
      }
    }
    removeTemporary.push(keymap.bind("escape", () => cancelSequence("Esc")));
    // The keys that finish the sequence come last, so they win.
    removeTemporary.push(
      keymap.bind("i", () => {
        endSequence();
        lastAction.set("go to issues (g i)");
      }),
    );
    timer = setTimeout(() => cancelSequence("timeout"), SEQUENCE_TIMEOUT_MS);
  }

  // NSH's Dialog does not stop key bindings, so no binding exists while a
  // dialog is open. A binding that fired would also consume the key from the
  // dialog's own controls. Esc is the dialog's own.
  effect(() => {
    if (dialogOpen()) return;
    const remove = [
      keymap.bind("g", startSequence, { when: "notEditing" }),
      keymap.bind("j", () => lastAction.set("single key j"), { when: "notEditing" }),
      keymap.bind("shift+/", () => lastAction.set("single key ?"), { when: "notEditing" }),
      keymap.bind("d", openDialog, { when: "notEditing" }),
      keymap.bind("mod+k", () => {
        const wasOpen = untracked(sequenceOpen);
        endSequence();
        lastAction.set(wasOpen ? "Cmd+K ran, sequence cancelled" : "Cmd+K ran");
      }),
    ];
    return () => {
      for (const r of remove) r();
    };
  });
  cleanup(endSequence);

  return { lastAction, sequenceOpen, cancelSequence };
}
