// The only place in the app that makes permanent key bindings (`keymap.bind`), apart from
// `sequence.ts`, which makes the temporary ones. `scripts/verify.sh` fails if any other file calls
// `keymap.bind`.
//
// NSH's `Dialog` does not stop bindings, and a binding that fires also takes the key from the
// dialog's own controls. So the bindings are removed while a layer is open, except the actions
// that the layer allows, and made again when the layer closes (docs/shortcuts.md, "Sequences").

import { cleanup, computed, effect, keymap, lifecycle } from "nsh";
import { windowState } from "nsh/desktop";

import type { Action, Context, Layer } from "./action";
import { candidates, hints, planBindings, type Hint } from "./plan";
import { setSequenceCanceller } from "./focus";
import { typesText } from "./keystroke";
import { ALL_STROKES, applyOverrides, overrides, recording } from "./overrides";
import { createSequence, type Pending } from "./sequence";
import { bindSystemWide, MAC_KEYS, type SystemKeys } from "./system-wide";

/** While a row of the Shortcuts tab records a key, no app key runs: the row takes every key (story 6.6). */
const RECORDING: Layer = { id: "record-key", allow: [], exclusive: true };

/** What the screen needs from the shortcut code. */
export interface Shortcuts {
  /** The open sequence, or `null`. */
  readonly pending: () => Pending | null;
  /** The actions that can run now and are enabled, with the key to show. The hint bar shows them. */
  readonly hints: () => Hint[];
  /** Runs an action by ID, as its key does: ends an open sequence. It ignores a disabled action
   * and one that cannot run here (another pane, or blocked by the open layer). The mouse and
   * the palette use it. */
  readonly run: (id: string) => void;
  /** Ends an open sequence. Call it when the focus moves to another control. */
  readonly cancelSequence: () => void;
  /** The first key of an action, as written in the list (`mod+\\`), or `undefined` if it has
   * none. Tooltips show it. */
  readonly keyOf: (id: string) => string | undefined;
  /** The label of an action. Buttons show it, so that the text is written once. It throws for an
   * action that is not in the list. */
  readonly labelOf: (id: string) => string;
  /** The actions with the keys a person chose in Settings in place of the defaults. */
  readonly actions: () => readonly Action[];
  /** The actions with their default keys, as the list gives them. */
  readonly defaults: readonly Action[];
  /** The system-wide actions (story 6.9) whose key macOS refused: another app holds it. */
  readonly refused: () => ReadonlySet<string>;
}

/** Binds the actions while the calling component lives. `context` is the pane that has the focus
 * and `layer` the top layer that is open. Both are read again when they change, and so are the keys
 * a person chose in Settings (`overrides.ts`). A change ends an open sequence. */
export function bindShortcuts(options: {
  actions: readonly Action[];
  context: () => Context;
  layer: () => Layer | null;
  /** Where the system-wide keys go (story 6.9). Default: macOS. */
  systemKeys?: SystemKeys;
}): Shortcuts {
  const defaults = options.actions;
  const actions = computed(() => applyOverrides(defaults, overrides()));
  const layer = () => (recording() !== null ? RECORDING : options.layer());

  const enabled = (action: Action) => action.enabled === undefined || action.enabled();

  /** Runs an action unless it is disabled. */
  function runAction(action: Action) {
    if (enabled(action)) action.run();
  }
  const sequence = createSequence(runAction);
  const refused = bindSystemWide(actions, runAction, options.systemKeys ?? MAC_KEYS);

  effect(() => {
    const plan = planBindings(actions(), options.context(), layer());
    sequence.cancel(); // the focus moved to another pane, or a layer opened or closed
    const own = plan.flatMap((b) => (b.entry.single !== null && !typesText(b.keystroke) ? [{ keystroke: b.keystroke, action: b.entry.single }] : []));
    const stops = plan.map(({ keystroke, entry, options: bindOptions }) =>
      keymap.bind(
        keystroke,
        () => {
          if (entry.single !== null) runAction(entry.single);
          // A sequence opens only if some target can run now. Otherwise the key does nothing.
          else if ([...entry.sequence.values()].some(enabled)) sequence.start(keystroke, entry.sequence, own);
        },
        bindOptions,
      ),
    );
    return () => stops.forEach((stop) => stop());
  });

  // While a row of the Shortcuts tab records, every keystroke goes to it (story 6.6). The layer above has removed the app's own
  // bindings. A plain Space or Return reaches the row too, not the focused button.
  effect(() => {
    const open = recording();
    if (open === null) return;
    const bindings = Object.fromEntries(ALL_STROKES.map((stroke) => [stroke, () => open.onKey(stroke)]));
    return keymap.bind(bindings, { when: "always", forFocus: true, overFocused: true });
  });

  // Leaving the app or the window ends a sequence.
  effect(() => {
    if (lifecycle() !== "active") sequence.cancel();
  });
  effect(() => {
    if (windowState()?.focused === false) sequence.cancel();
  });
  cleanup(sequence.cancel);
  // The shared controls of `src/ui/` end the sequence when they take the focus.
  cleanup(setSequenceCanceller(sequence.cancel));

  return {
    pending: sequence.pending,
    hints: computed(() => hints(actions(), options.context(), layer())),
    run(id) {
      // Only an action that could run now: in the focused pane (or global), or in the open layer
      // or allowed by it. Its keys do not matter: it may have none, or a pane may have replaced them.
      const { low, high } = candidates(actions(), options.context(), layer());
      const action = [...low, ...high].find((a) => a.id === id);
      if (action === undefined) return;
      sequence.cancel();
      runAction(action);
    },
    cancelSequence: sequence.cancel,
    keyOf: (id) => actions().find((a) => a.id === id)?.keys[0],
    labelOf(id) {
      const action = defaults.find((a) => a.id === id);
      if (action === undefined) throw new Error(`no action "${id}"`);
      return action.label;
    },
    actions,
    defaults,
    refused,
  };
}
