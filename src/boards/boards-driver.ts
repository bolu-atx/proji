// What the Planning and Sprint tests share: opening the real App.tsx on a view with a stand-in session (through `openList`, which
// replaces every Rust member that would touch the user's files or Jira). NONE OF THE TESTS THAT USE IT HAS BEEN RUN.

import { createStandIn } from "../issues/stand-in";
import { openList, type ListApp } from "../issues/test-driver";

export type { ListApp };

/** The saved choices of the made-up board: project APP, board 7. */
export const BOARD_STORAGE = { "boards.project": "APP", "boards.board.APP": "7" };

async function openBoardView(key: "mod+2" | "mod+3", wait: string, options: Parameters<typeof openList>[0] = {}) {
  const opened = await openList({ ...options, wait: "none", storage: { ...BOARD_STORAGE, ...options.storage } });
  await opened.app.waitFor("id:view-header"); // the Issues view mounts at once
  await opened.app.keyboard.press(key);
  await opened.app.waitFor(wait);
  return opened;
}

/** Opens the app and goes to Planning of the made-up board. It waits for the first group. */
export const openPlanning = (options: Parameters<typeof openList>[0] = {}) => openBoardView("mod+2", "id:row:sprint:1", options);

/** Opens the app and goes to Sprint of the made-up board. It waits for the lanes. */
export const openSprint = (options: Parameters<typeof openList>[0] = {}) => openBoardView("mod+3", "id:lanes", options);

/** Opens the app on a view and does not wait for anything: for states. */
export async function openBoardState(key: "mod+2" | "mod+3", options: Parameters<typeof openList>[0] = {}) {
  const opened = await openList({ ...options, wait: "none", storage: { ...options.storage } });
  await opened.app.waitFor("id:view-header");
  await opened.app.keyboard.press(key);
  return opened;
}

/** Runs an action by its name in the palette: the same action as its key. */
export async function viaPalette(app: ListApp, label: string) {
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", label);
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:palette-command"));
}

const ROW_IDS = ["sprint:1", "sprint:1/1", "sprint:1/2", "sprint:1/3", "sprint:1/4", "sprint:2", "sprint:2/5", "backlog", "backlog/1", "backlog/6", "backlog/7"];

/** The ID of the selected item among the Planning items that show, or `null`. */
export function selectedItem(app: ListApp): string | null {
  return ROW_IDS.find((id) => app.shows(`id:row:${id}`) && app.accessibility(`id:row:${id}`)?.selected === true) ?? null;
}

const CARD_IDS = ["1", "2", "3", "4", "5", "6", "9"];

/** The ID of the selected card, or `null`. */
export function selectedCard(app: ListApp): string | null {
  return CARD_IDS.find((id) => app.shows(`id:card:${id}`) && app.accessibility(`id:card:${id}`)?.selected === true) ?? null;
}

export { createStandIn };
