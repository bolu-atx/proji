// Choosing a row of a move menu with a number key (story 7.10). Only a list that is on screen can be chosen from: it adds itself when it
// is made and takes itself away when it goes. So a number does nothing between Sprint's two lists, and one that was pressed for the
// first list never chooses in the second. A number does what choosing its row does, with the same wait (`ChoiceList`'s `chooseAfter`).

import { signal, untracked } from "nsh";

import type { Action } from "../shortcuts/action";

/** A row, as far as a number needs it. */
interface Row {
  id: string;
  disabled?: boolean;
}
/** How long a list that sends is on screen before anything chooses in it: a number, Return or a press. The second tap of a double tap
 * comes before anyone can read the list. It is dropped, not kept. */
export const UNREAD_MS = 500;

interface NumberedList {
  rows: () => readonly Row[];
  choose: (id: string) => void;
}

/** The keys in the order of the rows. The number row and the keypad give the same keys. */
const KEYS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"] as const;

const shown = signal<NumberedList | null>(null);

/** Takes the number keys for a list. The result gives them back, unless another list has them by then. */
export function takeNumbers(list: NumberedList): () => void {
  shown.set(list);
  return () => {
    if (untracked(shown) === list) shown.set(null);
  };
}

/** The key of the row at `index`, or `undefined` from the eleventh row on. */
export const numberKey = (index: number): string | undefined => KEYS[index];

const rowAt = (index: number): Row | undefined => shown()?.rows()[index];

/** The IDs that the layer of a numbered menu allows. */
export const NUMBER_ACTIONS: readonly string[] = KEYS.map((key) => `menu.choose.${key}`);

/** One action for each key. They work only in a layer that allows them. Holding a key never repeats them. */
export function menuNumberActions(): Action[] {
  return KEYS.map((key, index) => ({
    id: `menu.choose.${key}`,
    label: `Choose row ${index + 1} of the menu`,
    group: "Boards",
    keys: [key],
    contexts: ["global"],
    layerOnly: true,
    overFocused: true,
    noHint: true,
    enabled: () => {
      const row = rowAt(index);
      return row !== undefined && row.disabled !== true;
    },
    run: () => {
      const list = untracked(shown);
      const row = untracked(() => rowAt(index));
      if (list !== null && row !== undefined && row.disabled !== true) list.choose(row.id);
    },
  }));
}
