import { computed } from "nsh";
import type { BoardSummary } from "jira";

import type { Shortcuts } from "../shortcuts/bind";
import { ChoiceList, type ChoiceItem } from "../ui/choice-list";
import { PopupMenu } from "../ui/popup-menu";
import type { BoardChoice } from "./board-state";

/** The project menu: the saved projects, the chosen one ticked. A choice shows that project's boards. */
export function ProjectMenu(props: { choice: BoardChoice; shortcuts: Shortcuts }) {
  const choice = () => props.choice;
  const items = computed<ChoiceItem[]>(() =>
    (choice().picker()?.projects ?? []).map((project) => ({
      id: project.key,
      label: `${project.name}, ${project.key}`,
      text: project.name,
      detail: project.key,
      checked: project.key === choice().project(),
    })),
  );
  const close = () => choice().controls.setProjectMenuOpen(false);
  return (
    <PopupMenu
      testID="project-button"
      label={props.shortcuts.labelOf("board.project")}
      keys={props.shortcuts.keyOf("board.project")}
      icon="list"
      width={260}
      open={choice().projectMenu()}
      onOpenChange={(open) => choice().controls.setProjectMenuOpen(open)}
      onCancel={close}
      disabled={items().length === 0}
    >
      <ChoiceList testID="project-menu" label="Project" items={items()} marks="tick" autoFocus empty={choice().picker()?.noProjectText} onSelect={(id) => choice().controls.chooseProject(id)} onCancel={close} />
    </PopupMenu>
  );
}

const rowOf = (board: BoardSummary, current: number | null): ChoiceItem => ({
  id: `board:${board.id}`,
  label: board.text === null || board.text === undefined ? board.name : `${board.name}. ${board.text}`,
  text: board.name,
  detail: board.text,
  end: board.wanted ? "Synced" : null,
  checked: board.id === current,
});

/** The board menu: the boards that Jira lists for the project (Rust's sentence under each), and, when five boards are synced
 * already, the synced boards of every project with a way to stop syncing one. A choice syncs the board and chooses it. */
export function BoardMenu(props: { choice: BoardChoice; shortcuts: Shortcuts }) {
  const choice = () => props.choice;
  const items = computed<ChoiceItem[]>(() => {
    const picker = choice().picker();
    if (picker === null) return [];
    const listed = picker.boards.map((board) => rowOf(board, choice().board()));
    // Only at the limit: nothing more can be synced until one stops.
    const full = picker.wanted.length >= picker.limit;
    const stops: ChoiceItem[] = full
      ? picker.wanted.map((board) => ({
          id: `stop:${board.id}`,
          label: `Stop syncing ${board.name}`,
          text: board.name,
          detail: "Stop syncing this board",
          checked: false,
        }))
      : [];
    return [...listed, ...stops];
  });
  const close = () => choice().controls.setBoardMenuOpen(false);
  return (
    <PopupMenu
      testID="board-button"
      label={props.shortcuts.labelOf("board.choose")}
      keys={props.shortcuts.keyOf("board.choose")}
      icon="kanban"
      width={320}
      open={choice().boardMenu()}
      onOpenChange={(open) => choice().controls.setBoardMenuOpen(open)}
      onCancel={close}
      disabled={items().length === 0}
    >
      <ChoiceList
        testID="board-menu"
        label="Board"
        items={items()}
        marks="tick"
        autoFocus
        footer={choice().picker()?.listText}
        empty={choice().picker()?.noBoardsText}
        onSelect={(id) => {
          const [kind, number] = id.split(":");
          const board = Number(number);
          if (kind === "board") void choice().controls.chooseBoard(board);
          else if (kind === "stop") void choice().controls.stopSyncing(board);
        }}
        onCancel={close}
      />
    </PopupMenu>
  );
}
