// The "Move to…" menu of Planning (story 8.4, point 2): the other groups of the board, from Rust's
// place text and titles. Choosing one moves the rows there at once. It keeps the IDs, the place
// and the board that the menu opened with: the choice sends the rows chosen then, even if the
// highlight, the filters or the data changed behind it.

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
      disabled={items().length === 0}
    >
      <ChoiceList testID="move-menu" label="Move to another group" items={items()} marks="none" autoFocus empty="There is no other group to move to." onSelect={(id) => planning().controls.moveToPlace(id)} onCancel={close} />
    </PopupMenu>
  );
}
