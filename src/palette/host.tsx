// The command palette and the shortcut help of an app layout window, and the one place where an
// action chosen from the palette runs. Neither exists in an onboarding window: the onboarding binds
// its own actions and adds none of these (story 4.4, "Decided", point 9).

import { cleanup, computed, effect, signal, untracked, View } from "nsh";
import type { CommandItem } from "nsh/base";

import type { Action } from "../shortcuts/action";
import type { Shortcuts } from "../shortcuts/bind";
import { allKeys, firstKey, helpItems, paletteItems } from "./commands";
import { CommandDialog } from "./command-dialog";
import type { LayerId, Layers } from "./layers";

export function PaletteHost(props: { actions: readonly Action[]; layers: Layers; shortcuts: Shortcuts }) {
  /** The action chosen from the palette, until it ran. */
  const pending = signal<string | null>(null);
  /** The actions by ID, with the keys a person chose (they can change in Settings). */
  const byId = computed(() => new Map(props.actions.map((action) => [action.id, action])));
  // The rows of the open layer, made once for each opening, from the context saved then: the enabled
  // state of a row is what it was as the layer opened. Untracked, so that what an action reads while
  // the rows are made does not rebuild them; `Command` does the filtering itself.
  const rows = computed<CommandItem[]>(() => {
    const open = props.layers.id();
    if (open === null) return [];
    return untracked(() => {
      const origin = props.layers.origin();
      return open === "palette" ? paletteItems(props.actions, origin) : helpItems(props.actions, origin);
    });
  });

  // The order of a chosen action. `onSelect` keeps its ID and closes the layer. The effect that
  // `bindShortcuts` made (before this one) plans the pane's bindings again in that commit. NSH gives
  // the focus back to the control that had it when it applies the close (`nsh-platform-macos`
  // `navigation.rs`: `close_modal` calls `restore_focus`). The action runs a frame later, so an action
  // that moves the focus is not undone by that. `Shortcuts.run` is the same path as a mouse press: it
  // checks the focused pane, the layer and `enabled` again. The ID is cleared first, so nothing can
  // run it twice. If the window is gone, or another layer opened meanwhile, it does not run.
  let gone = false;
  cleanup(() => {
    gone = true;
  });
  effect(() => {
    if (props.layers.id() !== null) return;
    const id = pending();
    if (id === null) return;
    pending.set(null);
    requestAnimationFrame(() => {
      if (gone || untracked(props.layers.id) !== null) return;
      untracked(() => props.shortcuts.run(id));
    });
  });

  /** A dialog may report its close late, when the other layer is open: it closes only its own. */
  function closeOnly(id: LayerId) {
    if (untracked(props.layers.id) === id) props.layers.close();
  }

  return (
    <View>
      <CommandDialog
        testID="palette"
        name="Command palette"
        listName="Actions"
        searchLabel="Search actions"
        placeholder="Search actions"
        empty="No actions match."
        emptyTestID="palette-empty"
        class="w-[560px] overflow-hidden rounded-(--radius) border border-border bg-popover shadow-2xl"
        open={() => props.layers.id() === "palette"}
        rows={rows}
        actions={byId()}
        keys={firstKey}
        onSelect={(id) => {
          pending.set(id);
          props.layers.close();
        }}
        onClose={() => closeOnly("palette")}
      />
      <CommandDialog
        testID="help"
        name="Keyboard shortcuts"
        listName="Shortcuts"
        searchLabel="Search shortcuts and keys"
        placeholder="Search shortcuts and keys"
        empty="No shortcuts match."
        emptyTestID="help-empty"
        class="w-[600px] overflow-hidden rounded-(--radius) border border-border bg-popover shadow-2xl"
        open={() => props.layers.id() === "help"}
        rows={rows}
        actions={byId()}
        keys={allKeys}
        onClose={() => closeOnly("help")}
      />
    </View>
  );
}
