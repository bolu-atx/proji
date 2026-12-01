// The "Move to…" menu of Planning (story 8.4, point 2): the other groups of the board, from Rust's
// place text and titles. Choosing one moves the rows there at once. The state (`planning-state.ts`)
// keeps what the menu opened with — the row IDs, their group, the board ID and the list of targets —
// and the choice sends exactly those rows: a refresh, a highlight, a filter or a board change behind
// the menu never changes what moves. The places come first, in Rust's order (active sprints, future sprints, the
// backlog). The four moves inside the group come last, with the same saved rows: they are how the mouse runs them. Grouped by person they are off, and the footer says why (Rust's words). This menu only shows those saved targets; the choice uses them.

import { computed, Text, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { UNREAD_MS } from "../ui/menu-numbers";
import { PopupMenu } from "../ui/popup-menu";
import type { Planning, RankKind } from "./planning-state";

/** The moves inside the group, with the action whose name each one shows. */
const RANKS: readonly (readonly [RankKind, string])[] = [
  ["up", "plan.moveUp"],
  ["down", "plan.moveDown"],
  ["first", "plan.moveFirst"],
  ["last", "plan.moveLast"],
];
const RANK = "rank:"; // a place is "backlog" or "sprint-<ID>", so it never starts with this

export function MoveMenu(props: { planning: Planning; shortcuts: Shortcuts }) {
  const planning = () => props.planning;
  const item = (id: string, text: string, disabled = false): ChoiceItem => ({ id, label: text, text, detail: null, checked: false, disabled });
  const items = computed<ChoiceItem[]>(() => [
    ...planning().moveTargets().map((target) => item(target.place, target.title)),
    ...RANKS.map(([kind, action]) => item(`${RANK}${kind}`, props.shortcuts.labelOf(action), planning().rankOff() !== null)),
  ]);
  const choose = (id: string) => {
    if (id.startsWith(RANK)) planning().controls.moveInGroup(id.slice(RANK.length) as RankKind);
    else planning().controls.moveToPlace(id);
  };
  const close = () => planning().controls.closeMoveTo();
  // On a real site the menu says where a move goes, and nothing can be chosen before anyone can read it.
  const note = computed(() => planning().changes()?.real()?.note); // an event with the same text changes nothing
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
      // key and the palette row), and when no row can move. It stays on while the menu is open: a
      // read behind it never disables it.
      disabled={planning().movesLocked() || !(planning().moveMenu() || planning().canMoveTo())}
    >
      <If when={note()}>
        {(text) => (
          <View class="border-b border-border px-3 py-1.5">
            <Text testID="move-menu-real" class="text-xs leading-4 text-warning">{text()}</Text>
          </View>
        )}
      </If>
      <ChoiceList chooseAfter={note() ? UNREAD_MS : undefined} chooseAfterFor={note()} testID="move-menu" label={props.shortcuts.labelOf("plan.moveTo")} items={items()} marks="none" numbered autoFocus empty="There is nowhere to move the rows." footer={planning().rankOff()} onSelect={choose} onCancel={close} />
    </PopupMenu>
  );
}
