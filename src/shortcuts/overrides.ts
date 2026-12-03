// The keys a person chose in Settings (story 6.6). The defaults stay in the action list; only the changes are saved, in NSH
// `Storage`, as a map from action ID to keys. `bindShortcuts` applies them, so the keys, the hints, the palette and the tooltips
// all follow at once. While a row of the Shortcuts tab records, `recording` holds it, no app key runs, and every key goes to it.
import { batch, signal, Storage } from "nsh";

import type { Action } from "./action";
import { checkActions } from "./check";
import { KEY_NAMES, parseKey, RESERVED } from "./keystroke";

const STORAGE_KEY = "shortcuts.overrides";

/** The keys a person chose, by action ID. An empty list: the action has no key. */
export const overrides = signal<Readonly<Record<string, readonly string[]>>>({});
/** The row that records a key now: its action, and what hears the key. `null` when none records. */
export const recording = signal<{ id: string; onKey: (stroke: string) => void } | null>(null);

let changed = false;

/** The actions with the chosen keys in place of their defaults. An ID that no action has is ignored. A changed action no longer
 * claims `replacesGlobal`: whether it still replaces a global key is checked again when it is recorded. */
export function applyOverrides(actions: readonly Action[], map: Readonly<Record<string, readonly string[]>>): readonly Action[] {
  return actions.map((action) => (map[action.id] === undefined ? action : { ...action, keys: map[action.id], replacesGlobal: undefined }));
}

function save(next: Readonly<Record<string, readonly string[]>>) {
  changed = true;
  overrides.set(next);
  // The keys apply until the app closes even if saving fails.
  Storage.setItem(STORAGE_KEY, JSON.stringify(next)).catch((error: unknown) => {
    console.error(`proji: could not save the shortcuts, so they will not survive a restart: ${error}`);
  });
}

/** Sets the keys of some actions; `null` puts back an action's default keys. */
export function setKeys(changes: Readonly<Record<string, readonly string[] | null>>) {
  const next: Record<string, readonly string[]> = { ...overrides() };
  for (const [id, keys] of Object.entries(changes)) {
    if (keys === null) delete next[id];
    else next[id] = keys;
  }
  save(next);
}

/** Puts back every default key. */
export function resetAllKeys() {
  save({});
}

/** Reads the saved keys when a window starts. A missing or unreadable value keeps the defaults. A change made before the read
 * finished wins. The state starts empty first: module signals outlive a window (docs/nsh.md, story 1.2). */
export async function loadOverrides() {
  changed = false;
  batch(() => {
    overrides.set({});
    recording.set(null);
  });
  try {
    const text = await Storage.getItem(STORAGE_KEY);
    if (text === null || changed) return;
    const value: unknown = JSON.parse(text);
    if (typeof value !== "object" || value === null || Array.isArray(value)) return;
    const read: Record<string, readonly string[]> = {};
    for (const [id, keys] of Object.entries(value)) {
      if (Array.isArray(keys) && keys.every((key) => typeof key === "string" && !("error" in parseKey(key)))) read[id] = keys;
    }
    overrides.set(read);
  } catch {
    // The defaults stay.
  }
}

// ---- recording ---------------------------------------------------------------------------------

/** Every keystroke a row can record: each key name with each set of modifiers, in the list's form, except macOS's own. While a
 * row records, `bindShortcuts` binds them all to it, so the key reaches the row and nothing else. */
export const ALL_STROKES: readonly string[] = (() => {
  const mods = ["mod", "ctrl", "alt", "shift"];
  const strokes: string[] = [];
  for (let set = 0; set < 16; set++) {
    for (const key of KEY_NAMES) {
      const stroke = [...mods.filter((_, i) => (set & (1 << i)) !== 0), key].join("+");
      if (!RESERVED.has(stroke)) strokes.push(stroke);
    }
  }
  return strokes;
})();

/** What a recorded key would do. */
export type Trial =
  | { kind: "ok" }
  /** The key cannot be used: macOS keeps it, or it is not a key name. */
  | { kind: "invalid"; text: string }
  /** Other actions use the key where this one runs: `take` gives each of them its keys without it. */
  | { kind: "conflict"; others: readonly Action[]; take: Readonly<Record<string, readonly string[]>> };

/** Whether two actions can be bound at the same time: a shared context, or a global action with a pane action. A dialog's keys
 * block the others while it is open, so a dialog action meets only another dialog action (docs/shortcuts.md, rule 6). */
function overlap(a: Action, b: Action): boolean {
  if (a.contexts.includes("dialog") || b.contexts.includes("dialog")) return a.contexts.includes("dialog") && b.contexts.includes("dialog");
  if (a.layerOnly === true || b.layerOnly === true) return false; // checked by `checkActions` below
  return a.contexts.some((context) => b.contexts.includes(context) || context === "global") || b.contexts.includes("global");
}

/** Checks `key` for action `id` against the other actions, with the chosen keys in place (`actions` are the defaults). */
export function tryKey(actions: readonly Action[], id: string, key: string): Trial {
  const parsed = parseKey(key);
  if ("error" in parsed) return { kind: "invalid", text: parsed.error };
  const current = applyOverrides(actions, overrides());
  const self = current.find((action) => action.id === id);
  if (self === undefined) return { kind: "invalid", text: `no action "${id}"` };
  const stroke = parsed.strokes[0];
  // A single keystroke collides with the same keystroke, and with a sequence that starts with it.
  const collides = (other: string) => {
    const strokes = parseKey(other);
    return !("error" in strokes) && strokes.strokes[0] === stroke;
  };
  const others = current.filter((action) => action.id !== id && overlap(action, self) && action.keys.some(collides));
  if (others.length > 0) {
    const take: Record<string, readonly string[]> = {};
    for (const other of others) take[other.id] = other.keys.filter((one) => !collides(one));
    return { kind: "conflict", others, take };
  }
  // Every other rule of the list (a dialog key, a context) still holds with the new key.
  const problems = checkActions(applyOverrides(actions, { ...overrides(), [id]: [stroke] })).filter((problem) => problem.includes(`"${id}"`) && !problem.includes("replaces no global key"));
  return problems.length === 0 ? { kind: "ok" } : { kind: "invalid", text: problems[0] };
}
