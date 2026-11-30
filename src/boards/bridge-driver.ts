// The Planning and Sprint tests' driver with the stand-in in the app (the bridge): the same names as `boards-driver.ts`, with a
// bridge client as the default stand-in, so a test never opens the app with a stand-in that would cross the host channel.

import { createStandInClient, type StandInClient } from "../issues/bridge-client";
import { openList as openListDriver, type ListOptions } from "../issues/test-driver";
import { openBoardState as openState, openPlanning as openPlan, openSprint as openSprintView } from "./boards-driver";

export { BOARD_STORAGE, selectedCard, selectedItem, viaPalette, type ListApp } from "./boards-driver";
export { createStandInClient as createStandIn, type StandInClient };

type Options = Omit<ListOptions, "stand"> & { stand?: StandInClient };
const withStand = (options: Options): Omit<ListOptions, "stand"> & { stand: StandInClient } => ({ ...options, stand: options.stand ?? createStandInClient() });

/** Opens the app with a bridge stand-in (a new one unless the test gives it). */
export const openList = (options: Options = {}) => openListDriver(withStand(options));
export const openPlanning = (options: Options = {}) => openPlan(withStand(options));
export const openSprint = (options: Options = {}) => openSprintView(withStand(options));
export const openBoardState = (key: "mod+2" | "mod+3", options: Options = {}) => openState(key, withStand(options));
