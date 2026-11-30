// What the timeline tests share: opening the real App.tsx on the Gantt view with a stand-in session (through
// `openList`, which replaces every Rust member that would touch the user's files or Jira), and reading
// what the stand-in was asked. NONE OF THE TESTS THAT USE IT HAS BEEN RUN.

import type { FrameRequest } from "jira";

import { createStandInClient, type StandInClient } from "../issues/bridge-client";
import { openList, type ListApp } from "../issues/test-driver";

export type { ListApp };

/** Opens the app and goes to the timeline of project 1 (`gantt.project` is saved). It waits for the rows. */
export async function openGantt(
  options: {
    stand?: StandInClient;
    width?: number;
    height?: number;
    colorScheme?: "light" | "dark";
    storage?: Record<string, string>;
    /** Wait for the rows (default), or only for the timeline's body (`"body"`), or for nothing (`"none"`). */
    wait?: "rows" | "body" | "none";
  } = {},
) {
  const { wait, ...rest } = options;
  const opened = await openList({ ...rest, stand: options.stand ?? createStandInClient(), wait: "none", storage: { "gantt.project": "1", ...options.storage } });
  await opened.app.waitFor("id:view-header"); // the Issues view mounts at once, with or without issues
  await opened.app.keyboard.press("mod+4");
  if (wait === "none") return opened;
  if (wait === "body") {
    await opened.app.waitFor("id:view-header");
    return opened;
  }
  await opened.app.waitFor("id:gantt-body");
  await opened.app.waitFor("id:row:100");
  return opened;
}

/** The last frame that the stand-in was asked for. */
export function lastFrame(stand: StandInClient): FrameRequest {
  const frames = stand.timeline.frames;
  return frames[frames.length - 1]!;
}

/** Runs an action by its name in the palette: the same action as its key. */
export async function viaPalette(app: ListApp, label: string) {
  await app.keyboard.press("mod+k");
  await app.waitFor("label:Search actions");
  await app.type("label:Search actions", label);
  await app.keyboard.press("enter");
  await app.waitUntil(() => !app.shows("id:palette-command"));
}

/** The IDs of the rows that show, top to bottom. */
export function rowsShown(app: ListApp): string[] {
  const ids = ["100", "120", "142", "143", "144", "151", "110", "112", "115", "133", "160", "170"];
  return ids.filter((id) => app.shows(`id:row:${id}`)).sort((a, b) => (app.layout(`id:row:${a}`)?.y ?? 0) - (app.layout(`id:row:${b}`)?.y ?? 0));
}

/** The ID of the selected row among the rows that show, or `null`. */
export function selectedRow(app: ListApp): string | null {
  return rowsShown(app).find((id) => app.accessibility(`id:row:${id}`)?.selected === true) ?? null;
}
