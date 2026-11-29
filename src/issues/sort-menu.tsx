import { computed } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { PopupMenu } from "../ui/popup-menu";
import type { Issues } from "./issues-state";

/** The sort menu in the view header: the four sorts (the one in use is ticked) and "Reverse the
 * sort order". Its words are Rust's (`ViewRead.sort`). A choice runs its action through the one
 * action list, so the menu, the palette and the keyboard run the same code, and the menu closes. */
export function SortMenu(props: { issues: Issues; shortcuts: Shortcuts }) {
  const filter = () => props.issues.filter;
  const info = () => props.issues.read()?.sort;
  const items = computed<ChoiceItem[]>(() => {
    const now = filter().sort();
    const options = (info()?.options ?? []).map((option) => ({
      id: option.key,
      label: props.shortcuts.labelOf(`list.sort.${option.key}`),
      text: option.text,
      checked: option.key === now.key,
    }));
    const reverse = { id: "reverse", label: props.shortcuts.labelOf("list.sort.reverse"), text: props.shortcuts.labelOf("list.sort.reverse"), checked: now.reverse };
    return options.length === 0 ? [] : [...options, reverse];
  });
  const close = () => filter().controls.setSortOpen(false);
  return (
    <PopupMenu
      testID="sort-button"
      label={info()?.name ?? "Sort"}
      icon="arrow-up-down"
      width={240}
      open={filter().sortOpen()}
      onOpenChange={(open) => filter().controls.setSortOpen(open)}
      onCancel={close}
      disabled={info() === undefined}
    >
      <ChoiceList
        testID="sort-menu"
        label="Sort"
        items={items()}
        marks="tick"
        autoFocus
        footer={info()?.text}
        onSelect={(id) => {
          props.shortcuts.run(id === "reverse" ? "list.sort.reverse" : `list.sort.${id}`);
          if (id !== "reverse") close();
        }}
        onCancel={close}
      />
    </PopupMenu>
  );
}
