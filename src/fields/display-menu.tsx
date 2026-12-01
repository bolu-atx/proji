import { computed } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { PopupMenu } from "../ui/popup-menu";
import type { Display } from "./display-state";
import { FIELD_NAMES, FIELDS, type Field } from "./fields";

/** The action, and the ID of its row. */
const BY_PERSON = "board.byPerson";

/** The "Display" menu in a view header (story 7.4): the three fields, each with a check box, and in
 * Planning and Sprint "Group by person" (stories 7.6 and 7.7). A choice
 * runs its action through the one action list, so the menu, the palette and the keyboard run the
 * same code. The menu stays open, for more than one choice. */
export function DisplayMenu(props: { display: Display; shortcuts: Shortcuts; note: string }) {
  const items = computed<ChoiceItem[]>(() => {
    const fields: ChoiceItem[] = FIELDS.map((field) => ({ id: field, label: FIELD_NAMES[field], text: FIELD_NAMES[field], checked: props.display.shown()[field] }));
    const group = props.display.byPerson;
    return group === undefined ? fields : [...fields, { id: BY_PERSON, label: "Group by person", text: "Group by person", checked: group.on() }];
  });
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
        label={props.display.byPerson === undefined ? "Shown fields" : "Shown fields and grouping"}
        items={items()}
        marks="box"
        autoFocus
        footer={props.note}
        onSelect={(id) => props.shortcuts.run(id === BY_PERSON ? BY_PERSON : `list.show.${id as Field}`)}
        onCancel={close}
      />
    </PopupMenu>
  );
}
