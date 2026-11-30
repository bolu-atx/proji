// What the Planning and Sprint tests share: opening the app on a view with a stand-in session (through `openList`, which
// replaces every Rust member that would touch the user's files or Jira). A test that gives `stand` a bridge client
// (`createStandInClient`, see `bridge-driver.ts`) drives the stand-in that lives in the app; with a plain stand-in, or none, it is the plain one.

import type { StandInClient } from "../issues/bridge-client";
import { createStandIn } from "../issues/stand-in";
import { openList, type ListApp, type ListOptions, type Opened } from "../issues/test-driver";

type StandIn = ReturnType<typeof createStandIn>;
type Plain = Omit<ListOptions, "stand"> & { stand?: StandIn };
type Bridged = Omit<ListOptions, "stand"> & { stand: StandInClient };

export type { ListApp };

/** The saved choices of the made-up board: project APP, board 7. */
export const BOARD_STORAGE = { "boards.project": "APP", "boards.board.APP": "7" };

async function openBoardView(key: "mod+2" | "mod+3", wait: string, options: ListOptions = {}) {
  const opened = await openAny({ ...options, wait: "none", storage: { ...BOARD_STORAGE, ...options.storage } });
  await opened.app.waitFor("id:view-header"); // the Issues view mounts at once
  await opened.app.keyboard.press(key);
  await opened.app.waitFor(wait);
  return opened;
}

/** `openList` for either stand-in. SAFETY: `ListOptions` holds one or the other; the overloads below give each caller its own type back. */
const openAny = openList as (options: ListOptions) => Promise<Opened<StandIn> | Opened<StandInClient>>;

/** Opens the app and goes to Planning of the made-up board. It waits for the first group. */
export function openPlanning(options: Bridged): Promise<Opened<StandInClient>>;
export function openPlanning(options?: Plain): Promise<Opened<StandIn>>;
export function openPlanning(options: ListOptions = {}) {
  return openBoardView("mod+2", "id:row:sprint:1", options);
}

/** Opens the app and goes to Sprint of the made-up board. It waits for the lanes. */
export function openSprint(options: Bridged): Promise<Opened<StandInClient>>;
export function openSprint(options?: Plain): Promise<Opened<StandIn>>;
export function openSprint(options: ListOptions = {}) {
  return openBoardView("mod+3", "id:lanes", options);
}

/** Opens the app on a view and does not wait for anything: for states. */
export function openBoardState(key: "mod+2" | "mod+3", options: Bridged): Promise<Opened<StandInClient>>;
export function openBoardState(key: "mod+2" | "mod+3", options?: Plain): Promise<Opened<StandIn>>;
export async function openBoardState(key: "mod+2" | "mod+3", options: ListOptions = {}) {
  const opened = await openAny({ ...options, wait: "none", storage: { ...options.storage } });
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
