// The board choice that Planning and Sprint SHARE (stories 7.2 and 7.3): the project, the board of each project, the
// saved choices of each board, and what the choice says to the person. Rust owns every rule and every sentence (which boards
// exist, which type works, the limit of five, the state of a board: `Session.readBoardPicker`, `setBoardWanted`,
// `refreshBoard`). This file keeps what a person chose and the order of the calls.
//
// Choosing a board calls `setBoardWanted` (the board is then synced, at most five) and says so. It never starts a second issue
// sync: the board is read by the schedule that already runs, or by "Refresh this board". The window has ONE session, in the Issues
// state (`issues.session`): this state only uses it, so a view switch opens nothing and starts nothing.

import { batch, cleanup, computed, effect, signal, untracked } from "nsh";
import type { BoardPicker, Filters } from "jira";

import type { Issues } from "../issues/issues-state";
import { createReader } from "../issues/read-loop";
import type { Layer } from "../shortcuts/action";
import { saveShown } from "../fields/fields";
import { defaults, loadSaved, saveByPerson, saveSprintByPerson, saveBoard, saveClosed, saveHide, savePick, savePlanningFilters, saveProject, saveSprintFilters, type BoardChoices, type SprintPick } from "./choices";

const NOTICE_MS = 6000;
const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** What is said when a board is chosen. It holds no data: Rust's state of the board follows in the view. */
export const NOW_SYNCED = "proji now syncs this board. The first read can take a while.";
export const STOPPED = "proji stopped syncing this board. The saved data is kept.";

/** Makes the state. Call it in a component. `active` says whether Planning or Sprint is on screen: while neither is, a change only marks the choice as old. */
export function createBoardChoice(options: { issues: Issues; active: () => boolean }) {
  const { issues } = options;
  const loaded = signal(false);
  const project = signal<string | null>(null);
  const boards = signal<Record<string, number>>({});
  const byBoard = signal<Record<number, BoardChoices>>({});
  const picker = signal<BoardPicker | null>(null);
  const pickerError = signal<string | null>(null);
  const notice = signal<string | null>(null);
  const boardMenu = signal(false);
  const projectMenu = signal(false);
  let dirty = false;
  let closed = false;
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  /** The window sets this: it moves the keyboard focus to the main area. */
  const focus = { main: () => {} };
  const session = () => issues.session();

  function say(text: string | null) {
    clearTimeout(noticeTimer);
    notice.set(text);
    if (text !== null) noticeTimer = setTimeout(() => notice.set(null), NOTICE_MS);
  }

  /** The project whose boards show: Rust says which saved project it is. */
  const current = computed<string | null>(() => picker()?.project ?? null);
  /** The chosen board of that project. */
  const board = computed<number | null>(() => {
    const key = current();
    return key === null ? null : (boards()[key] ?? null);
  });
  const choicesOf = (id: number | null): BoardChoices => (id === null ? defaults() : (byBoard()[id] ?? defaults()));

  function patch(id: number, next: Partial<BoardChoices>, persist: "closed" | "planningFilters" | "sprintFilters" | "pick" | "planningFields" | "sprintFields" | "byPerson" | "sprintByPerson" | "hide") {
    const now = untracked(() => choicesOf(id));
    const merged = { ...now, ...next };
    byBoard.update((all) => ({ ...all, [id]: merged }));
    if (persist === "closed") saveClosed(id, merged.closed);
    else if (persist === "planningFilters") savePlanningFilters(id, merged.planningFilters);
    else if (persist === "sprintFilters") saveSprintFilters(id, merged.sprintFilters);
    else if (persist === "planningFields") saveShown("planning", id, merged.planningFields);
    else if (persist === "sprintFields") saveShown("sprint", id, merged.sprintFields);
    else if (persist === "byPerson") saveByPerson(id, merged.byPerson);
    else if (persist === "sprintByPerson") saveSprintByPerson(id, merged.sprintByPerson);
    else if (persist === "hide") saveHide(id, merged.hide);
    else savePick(id, merged.pick);
  }

  const reader = createReader<string | null, BoardPicker>({
    run: (key) => {
      const open = session();
      return open === null ? Promise.reject(new Error("The saved issues are not open.")) : open.readBoardPicker(key);
    },
    query: () => untracked(project),
    fresh: (result) => {
      const now = untracked(picker);
      return !(now !== null && now.project === result.project && result.revision < now.revision);
    },
    accept: (result) => {
      batch(() => {
        picker.set(result);
        pickerError.set(null);
      });
      // The only project is the project. A saved project that is gone is dropped by Rust (`project` is empty).
      if (result.project === null && result.projects.length === 1 && untracked(project) === null) controls.chooseProject(result.projects[0]!.key);
      return Promise.resolve();
    },
    failed: (text) => pickerError.set(text),
  });

  function request() {
    if (!untracked(loaded) || session() === null) return;
    reader.request();
  }

  const controls = {
    chooseProject(key: string) {
      const fromMenu = untracked(projectMenu);
      batch(() => {
        project.set(key);
        projectMenu.set(false);
      });
      // A choice in the menu gives the focus back to the view, or Return on the menu's button would open it again.
      if (fromMenu) focus.main();
      saveProject(key);
      request();
    },
    /** Syncs the board and chooses it. Rust's sentence says what a refusal is (the limit of five, an unsupported board). */
    async chooseBoard(id: number) {
      const key = untracked(current);
      const open = session();
      if (key === null || open === null) return;
      boardMenu.set(false);
      try {
        const result = await open.setBoardWanted(id, true);
        if (closed) return;
        if (result.outcome === "set") {
          boards.update((all) => ({ ...all, [key]: id }));
          saveBoard(key, id);
          say(NOW_SYNCED);
          focus.main();
        } else {
          say(result.text ?? null);
          boardMenu.set(true); // the refusal says why, and the menu (which keeps the focus) offers "stop syncing" for another board
        }
      } catch (error) {
        say(message(error));
        focus.main();
      }
      request();
    },
    /** Stops syncing one board. Its saved data is kept. */
    async stopSyncing(id: number) {
      const open = session();
      if (open === null) return;
      try {
        const result = await open.setBoardWanted(id, false);
        if (closed) return;
        say(result.outcome === "set" ? STOPPED : (result.text ?? null));
      } catch (error) {
        say(message(error));
      }
      request();
    },
    /** Reads the chosen board from Jira now. Rust's sentence says if it waits or cannot. */
    async refresh() {
      const id = untracked(board);
      const open = session();
      if (id === null || open === null) return;
      try {
        const result = await open.refreshBoard(id);
        if (!closed) say(result.text ?? null);
      } catch (error) {
        say(message(error));
      }
    },
    openBoardMenu() {
      boardMenu.set(true);
    },
    openProjectMenu() {
      projectMenu.set(true);
    },
    setBoardMenuOpen(open: boolean) {
      if (open === untracked(boardMenu)) return;
      boardMenu.set(open);
      if (!open) focus.main();
    },
    setProjectMenuOpen(open: boolean) {
      if (open === untracked(projectMenu)) return;
      projectMenu.set(open);
      if (!open) focus.main();
    },
    reload: request,
  };

  async function start() {
    const saved = await loadSaved();
    if (closed) return;
    batch(() => {
      boards.set(saved.boards);
      byBoard.set(saved.byBoard);
      if (saved.project !== null) project.set(saved.project);
      loaded.set(true);
    });
  }
  void start();

  // Read when a view is on screen and the session is open, and again after a change that came while none was.
  effect(() => {
    const on = options.active();
    const ready = loaded() && session() !== null;
    if (!on || !ready) return;
    untracked(() => {
      if (picker() === null || dirty) {
        dirty = false;
        request();
      }
    });
  });
  const stop = issues.onChange(() => {
    if (untracked(options.active)) request();
    else dirty = true;
  });
  cleanup(() => {
    closed = true;
    reader.close();
    stop();
    clearTimeout(noticeTimer);
  });

  /** A layer while a menu is open: the app's keys are off, so typing in the menu only types. */
  const layer = computed<Layer | null>(() => (boardMenu() || projectMenu() ? { id: "board-menu", allow: [] } : null));

  return {
    controls,
    loaded: loaded as () => boolean,
    project: current,
    board,
    picker: picker as () => BoardPicker | null,
    pickerError: pickerError as () => string | null,
    notice: notice as () => string | null,
    boardMenu: boardMenu as () => boolean,
    projectMenu: projectMenu as () => boolean,
    layer,
    focus,
    choicesOf,
    patch,
    say,
    /** The board that is chosen and whether Refresh can run: a board is chosen. */
    canRefresh: () => board() !== null,
    canChoose: () => current() !== null && (picker()?.boards.length ?? 0) > 0,
    isLoaded: () => loaded() && picker() !== null,
  };
}

/** The shared board choice. */
export type BoardChoice = ReturnType<typeof createBoardChoice>;
export type { SprintPick, Filters };
