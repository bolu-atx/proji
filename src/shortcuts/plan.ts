// Decides which bindings exist for a focus and a layer. No NSH calls: `bind.ts` makes the
// bindings from this plan, and tests read the plan.

import type { KeyBindingOptions } from "nsh";

import type { Action, Context, Layer } from "./action";
import { parseKey, typesText } from "./keystroke";

/** What one keystroke does when it is pressed. A key is either one action, or the start of
 * sequences: `sequence` maps the second keystroke to its action. */
export interface Entry {
  readonly single: Action | null;
  readonly sequence: ReadonlyMap<string, Action>;
}

/** One `keymap.bind` call. */
export interface Binding {
  readonly keystroke: string;
  readonly entry: Entry;
  readonly options: KeyBindingOptions;
}

/** The actions that can run now, in two groups. With no layer, `low` is the global actions and `high`
 * the focused pane's. With a layer, `low` is the actions that it allows by ID and `high` every
 * `dialog` action, also those of dialogs that are not open (none for an `exclusive` layer). `ranked` decides which one wins. */
export function candidates(actions: readonly Action[], context: Context, layer: Layer | null): { low: Action[]; high: Action[] } {
  const low = (a: Action) => (layer === null ? a.contexts.includes("global") && a.layerOnly !== true : !a.contexts.includes("dialog") && layer.allow?.includes(a.id) === true);
  const high = (a: Action) => (layer === null ? !a.contexts.includes("global") && a.contexts.includes(context) : layer.exclusive !== true && a.contexts.includes("dialog"));
  return { low: actions.filter(low), high: actions.filter((a) => !low(a) && high(a)) };
}

/** The same actions, where a later one replaces an earlier one with the same key. With no layer, the
 * pane's action wins over a global one. With a layer, an action that the layer ALLOWS wins over a
 * `dialog` action: that one can belong to another dialog that is not open ("Search Jira" must never
 * take Cmd+Enter from "Post the comment" in the comment editor). */
function ranked({ low, high }: { low: Action[]; high: Action[] }, layer: Layer | null): Action[] {
  return layer === null ? [...low, ...high] : [...high, ...low];
}

/** Whether `action` could run now: it works in the focused pane or globally (or in the open layer, or
 * in the ones that layer allows) and it is enabled. The palette shows the others as disabled, and
 * `Shortcuts.run` checks the same before it runs one. */
export function canRunNow(action: Action, context: Context, layer: Layer | null): boolean {
  const { low, high } = candidates([action], context, layer);
  return low.length + high.length > 0 && (action.enabled?.() ?? true);
}

/** Which keystroke starts what. A higher-ranked action replaces the whole entry of a lower one,
 * except that two sequences with the same first keystroke are merged. */
function entries(list: readonly Action[]): Map<string, Entry> {
  const map = new Map<string, Entry>();
  for (const action of list) {
    for (const key of action.keys) {
      const parsed = parseKey(key);
      if ("error" in parsed) continue; // `checkActions` reports it
      const [first, second] = parsed.strokes;
      if (second === undefined) {
        map.set(first, { single: action, sequence: new Map() });
        continue;
      }
      const old = map.get(first);
      const sequence = new Map(old?.single === null ? old.sequence : []);
      map.set(first, { single: null, sequence: sequence.set(second, action) });
    }
  }
  return map;
}

/** An action and the key to show for it. */
export interface Hint {
  readonly action: Action;
  /** The first of its keys that runs it now. */
  readonly key: string;
}

/** The actions that can run now and are enabled, with the first key that runs each: what the hint
 * bar offers. The pane's come first. A global action whose keys a pane replaced is left out. */
export function hints(actions: readonly Action[], context: Context, layer: Layer | null): Hint[] {
  const { low, high } = candidates(actions, context, layer);
  const map = entries(ranked({ low, high }, layer));
  const runs = (action: Action, key: string) => {
    const parsed = parseKey(key);
    if ("error" in parsed) return false;
    const [first, second] = parsed.strokes;
    const entry = map.get(first);
    return (second === undefined ? entry?.single : entry?.sequence.get(second)) === action;
  };
  return [...high, ...low].flatMap((action) => {
    const key = action.keys.find((k) => runs(action, k));
    return key !== undefined && action.noHint !== true && (action.enabled?.() ?? true) ? [{ action, key }] : [];
  });
}

/** The permanent bindings for the actions that can run now. */
export function planBindings(actions: readonly Action[], context: Context, layer: Layer | null): Binding[] {
  // A system-wide key is macOS's, not the window's (`system-wide.ts`).
  const { low, high } = candidates(actions, context, layer);
  const inWindow = (list: Action[]) => list.filter((action) => action.systemWide !== true);
  return [...entries(ranked({ low: inWindow(low), high: inWindow(high) }, layer))].map(([keystroke, entry]) => {
    // `when: "always"` fires while a text input has the focus, even when the input uses the
    // keystroke itself (NSH's `When::Auto` stays out of the way of such keys). It is only honored
    // for keystrokes that never type text: a plain key must never run while the person types.
    // Escape types nothing, and NSH counts it as a key that edits text: with `always` it still fires in a focused field.
    const always = entry.single?.when === "always" && (!typesText(keystroke) || keystroke === "escape");
    const options: KeyBindingOptions = {
      // A sequence starts with a plain key. A key that a focused `Tree` takes for typeahead must
      // still start it.
      overFocused: entry.single?.overFocused === true || entry.single === null,
      repeat: entry.single?.repeat === true,
      ...(always ? { when: "always" as const } : {}),
      ...(!always && typesText(keystroke) ? { when: "notEditing" as const } : {}),
      // A focused control keeps its Space and Return unless the action asks for them.
      ...(entry.single?.forFocus === true ? { forFocus: true } : {}),
    };
    return { keystroke, entry, options };
  });
}
