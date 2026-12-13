// The types of the action list. See docs/shortcuts.md, "One action list".

/** Where an action works. A pane's actions work while that pane has the focus. `settings` is the main area while the Settings view shows. `relations` is the details
 * pane while its relationships have the focus (story 4.2): an action of the pane that should work there lists both.
 * `dialog` actions
 * work only while a layer (a dialog) is open. */
export type Context = "global" | "list" | "planning" | "sprint" | "timeline" | "map" | "details" | "relations" | "settings" | "dialog";

/** Every context, for checks. */
export const CONTEXTS: readonly Context[] = ["global", "list", "planning", "sprint", "timeline", "map", "details", "relations", "settings", "dialog"];

/** One thing a person can do. The keyboard, the mouse and (later) the palette all run `run`. */
export interface Action {
  /** Stable name, such as `issue.copyKey`. */
  readonly id: string;
  /** Short text that starts with a verb, such as "Copy issue key". */
  readonly label: string;
  /** Section in the palette and help. */
  readonly group: string;
  /** Shortcuts. Each one is a keystroke (`mod+k`) or two plain keystrokes joined by a space (`g i`). */
  readonly keys: readonly string[];
  /** Where it works: at least one context, no duplicates. `global` cannot be mixed with a pane or
   * with `dialog`. An action that works in several panes (such as "Copy issue key" in the list
   * and in the details) lists them all. */
  readonly contexts: readonly Context[];
  /** Whether the action can run now. Default: always. A disabled action's shortcut does nothing. */
  readonly enabled?: () => boolean;
  readonly run: () => void;
  /** Holding the key repeats the action. Only movement does. Default: no. */
  readonly repeat?: boolean;
  /** A pane action that takes a key from a global action says so with this. */
  readonly replacesGlobal?: boolean;
  /** A plain Space or Enter of this action takes the key before a focused control (a button, a
   * row). Default: no, so that a focused control keeps these keys. */
  readonly forFocus?: boolean;
  /** The key beats the keys of a focused component, such as the letters and arrows of a `Tree`. Default: no. */
  readonly overFocused?: boolean;
  /** The key fires while a text input has the focus, even when the input uses the keystroke itself
   * (a multiline field takes Cmd+Enter as a line break). Only for keystrokes that never type text
   * (they hold `mod`, `ctrl` or `alt`) and for Esc: a plain key must never run while the person types. Default:
   * no, so a binding stays out of the way of text. */
  readonly when?: "always";
  /** The action works only while a layer that allows it is open, never with no layer, and the palette does not list it. It is for
   * a layer's own key (Esc of the change screens). It cannot collide with a pane's key: a layer blocks those. Default: no. */
  readonly layerOnly?: boolean;
  /** The hint bar leaves the action out: its key shows somewhere else, such as on a menu row. Default: no. */
  readonly noHint?: boolean;
  /** Its key works from any app, also when proji is not in front (story 6.9): `system-wide.ts` gives it to macOS
   * (`GlobalShortcut`), never to `keymap`. Only a `global` action with at most one key that holds `mod`, `ctrl` or `alt`. Default: no. */
  readonly systemWide?: boolean;
}

/** A layer, such as a dialog, that is open above the panes. It blocks every action except the
 * `dialog` actions and the ones named in `allow`. */
export interface Layer {
  readonly id: string;
  /** IDs of actions that still run while the layer is open. */
  readonly allow?: readonly string[];
  /** Only the allowed actions run, not the `dialog` ones either: they can belong to a screen below this layer. */
  readonly exclusive?: boolean;
}
