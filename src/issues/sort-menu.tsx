import { computed } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { PopupMenu } from "../ui/popup-menu";
import type { Issues } from "./issues-state";

/** The sort menu in the view header: the sorts (the one in use is ticked) and "Reverse the sort
 * order", and in the grouped list also the groupings (story 7.5). The names are Rust's
 * (`ViewRead.sort` and `ViewRead.group`). A choice runs its action through the one action list, so
 * the menu, the palette and the keyboard run the same code, and the menu closes. */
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
    const grouping = props.issues.layout() === "status" ? props.issues.read()?.group : undefined;
    const groups = (grouping?.options ?? []).map((option) => ({
      id: `group.${option.by}`,
      label: props.shortcuts.labelOf(`list.group.${option.by}`),
      text: `Group by ${option.text.toLowerCase()}`,
      checked: option.by === grouping?.by,
    }));
    return options.length === 0 ? [] : [...options, reverse, ...groups];
  });
  /** What the menu is for: in the grouped list also what it groups by. */
  const named = () => {
    const sort = info()?.name ?? "Sort";
    const grouping = props.issues.layout() === "status" ? props.issues.read()?.group : undefined;
    return grouping === undefined ? sort : `${sort}. ${grouping.text}`;
  };
  const close = () => filter().controls.setSortOpen(false);
  return (
    <PopupMenu
      testID="sort-button"
      label={named()}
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
        tall
        footer={info()?.text}
        onSelect={(id) => {
          props.shortcuts.run(id.startsWith("group.") ? `list.${id}` : `list.sort.${id}`);
          close();
        }}
        onCancel={close}
      />
    </PopupMenu>
  );
}
