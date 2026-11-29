// Reads the keystrokes of the action list. NSH's own rules are in `KeyBindingOptions` and `Keymap`
// of `.nsh/types/nsh/index.d.ts`. These are the keystrokes that the list accepts.

const MODIFIERS = ["mod", "ctrl", "alt", "shift"] as const;
/** Every key name that the list accepts. */
export const KEY_NAMES = [
  "plus", "minus", "space", "enter", "escape", "tab", "backspace", "delete", "insert",
  "up", "down", "left", "right", "home", "end", "pageup", "pagedown",
  ..."abcdefghijklmnopqrstuvwxyz0123456789".split(""),
  "[", "]", "\\", ";", "'", ",", ".", "/", "`",
  ...Array.from({ length: 24 }, (_, i) => `f${i + 1}`),
];
const KEYS = new Set(KEY_NAMES);

// The keys macOS keeps. NSH throws on them. `mod+alt+h` was found by trying every combination
// (docs/shortcuts.md, "Sequences").
/** The keystrokes that macOS keeps. */
export const RESERVED = new Set(["mod+q", "mod+h", "mod+m", "mod+ctrl+f", "mod+alt+h"]);

/** The parts of a keystroke. */
function parseStroke(text: string): { stroke: string } | { error: string } {
  const parts = text.split("+");
  const key = parts.pop() ?? "";
  if (!KEYS.has(key)) return { error: `"${key}" is not a key name` };
  const mods = new Set<string>();
  for (const part of parts) {
    if (!(MODIFIERS as readonly string[]).includes(part)) return { error: `"${part}" is not a modifier (mod, ctrl, alt, shift)` };
    if (mods.has(part)) return { error: `modifier "${part}" is repeated` };
    mods.add(part);
  }
  const stroke = [...MODIFIERS.filter((m) => mods.has(m)), key].join("+");
  if (RESERVED.has(stroke)) return { error: `macOS keeps "${stroke}"` };
  return { stroke };
}

/** Whether a keystroke can type text: it has no `mod`, `ctrl` or `alt`. Such a key must not run
 * while a person types. */
export function typesText(stroke: string): boolean {
  return stroke.split("+").slice(0, -1).every((m) => m === "shift");
}

/** Whether a plain Space or Return press the focused control, unless a binding says `forFocus`. */
export function pressesFocus(stroke: string): boolean {
  return typesText(stroke) && /(^|\+)(space|enter)$/.test(stroke);
}

/** Reads one entry of `Action.keys`: one keystroke, or two keystrokes of text keys joined by a
 * space. Gives the keystrokes in their canonical form (`mod`, `ctrl`, `alt`, `shift`, then the
 * key, all lower case), or what is wrong. */
export function parseKey(text: string): { strokes: string[] } | { error: string } {
  const strokes: string[] = [];
  const texts = text.split(" ");
  if (texts.length > 2) return { error: "a sequence has two keystrokes" };
  for (const part of texts) {
    const parsed = parseStroke(part);
    if ("error" in parsed) return parsed;
    if (texts.length === 2 && !typesText(parsed.stroke)) return { error: `"${parsed.stroke}" cannot be part of a sequence: it has mod, ctrl or alt` };
    // Esc always cancels an open sequence.
    if (texts.length === 2 && parsed.stroke.endsWith("escape")) return { error: "Esc cannot be part of a sequence: it cancels the sequence" };
    strokes.push(parsed.stroke);
  }
  return { strokes };
}
