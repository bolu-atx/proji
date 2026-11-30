import { computed } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { PopupMenu } from "../ui/popup-menu";
import type { Display } from "./display-state";
import { FIELD_NAMES, FIELDS, type Field } from "./fields";

/** The "Display" menu in a view header (story 7.4): the three fields, each with a check box. A choice
 * runs its action through the one action list, so the menu, the palette and the keyboard run the
 * same code. The menu stays open, for more than one choice. */
export function DisplayMenu(props: { display: Display; shortcuts: Shortcuts; note: string }) {
  const items = computed<ChoiceItem[]>(() =>
    FIELDS.map((field) => ({ id: field, label: FIELD_NAMES[field], text: FIELD_NAMES[field], checked: props.display.shown()[field] })),
  );
  const close = () => props.display.setOpen(false);
  return (
    <PopupMenu
      testID="display-button"
      label={props.shortcuts.labelOf("list.display")}
      keys={props.shortcuts.keyOf("list.display")}
      icon="sliders-horizontal"
      width={240}
      open={props.display.open()}
      onOpenChange={(open) => props.display.setOpen(open)}
      onCancel={close}
      disabled={!props.display.ready()}
    >
      <ChoiceList
        testID="display-menu"
        label="Shown fields"
        items={items()}
        marks="box"
        autoFocus
        footer={props.note}
        onSelect={(id) => props.shortcuts.run(`list.show.${id as Field}`)}
        onCancel={close}
      />
    </PopupMenu>
  );
}
