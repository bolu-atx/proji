// The "Move to…" menu of Planning (story 8.4, point 2): the other groups of the board, from Rust's
// place text and titles. Choosing one moves the rows there at once. The state (`planning-state.ts`)
// keeps what the menu opened with — the row IDs, their group, the board ID and the list of targets —
// and the choice sends exactly those rows: a refresh, a highlight, a filter or a board change behind
// the menu never changes what moves. This menu only shows those saved targets; the choice uses them.

import { computed } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { PopupMenu } from "../ui/popup-menu";
import type { Planning } from "./planning-state";

export function MoveMenu(props: { planning: Planning; shortcuts: Shortcuts }) {
  const planning = () => props.planning;
  const items = computed<ChoiceItem[]>(() =>
    planning()
      .moveTargets()
      .map((target) => ({
        id: target.place,
        label: target.title,
        text: target.title,
        detail: null,
        checked: false,
      })),
  );
  const close = () => planning().controls.closeMoveTo();
  return (
    <PopupMenu
      testID="move-button"
      label={props.shortcuts.labelOf("plan.moveTo")}
      keys={props.shortcuts.keyOf("plan.moveTo")}
      icon="arrow-up-down"
      width={280}
      open={planning().moveMenu()}
      onOpenChange={(open) => {
        if (open) planning().controls.openMoveTo();
        else close();
      }}
      onCancel={close}
      // The button is off while moves are locked or being sent (the same state that disables the
      // key and the palette row), and when there is no other group. The saved targets keep the
      // menu open while it is: a read behind it never disables it.
      disabled={items().length === 0 || planning().movesLocked()}
    >
      <ChoiceList testID="move-menu" label="Move to another group" items={items()} marks="none" autoFocus empty="There is no other group to move to." onSelect={(id) => planning().controls.moveToPlace(id)} onCancel={close} />
    </PopupMenu>
  );
}
