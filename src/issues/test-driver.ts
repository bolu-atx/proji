// What the issue list tests share: opening the real App.tsx with every stand-in (through
// `openRealApp`, the only safe way) and reading the screen. NONE OF THE TESTS THAT USE IT HAS BEEN RUN.

import type { Report } from "jira";

import { openRealApp } from "../setup/open-app";
import { goodReport } from "../setup/sample-reports";
import { createStandIn } from "./stand-in";

export type StandIn = ReturnType<typeof createStandIn>;

/** Opens the real app with a stand-in session. `open` records the addresses that "Open in Jira" asked
 * for, `copied` the texts that "Copy issue key" wrote, `checks` counts the setup checks. Nothing opens a
 * browser, touches the clipboard, reads the settings file or opens a database. */
export async function openList(
  options: {
    stand?: StandIn;
    width?: number;
    height?: number;
    colorScheme?: "light" | "dark";
    storage?: Record<string, string>;
    openOk?: boolean;
    copyOk?: boolean;
    check?: () => Promise<Report>;
    /** Wait for the list (default). `"none"` returns at once. */
    wait?: "list" | "none";
  } = {},
) {
  const stand = options.stand ?? createStandIn();
  const opened: string[] = [];
  const copied: string[] = [];
  const checks = { calls: 0 };
  const opens = { calls: 0 };
  const app = await openRealApp("../../App.tsx", {
    width: options.width,
    height: options.height,
    colorScheme: options.colorScheme,
    storage: options.storage,
    library: () => {
      opens.calls++;
      return Promise.resolve(stand.session);
    },
    check: () => {
      checks.calls++;
      return options.check === undefined ? Promise.resolve(goodReport()) : options.check();
    },
    openUrl: (url) => {
      opened.push(url);
      return Promise.resolve({ opened: options.openOk !== false });
    },
    writeText: (text) => {
      copied.push(text);
      return Promise.resolve(options.copyOk === false ? "failed" : "written");
    },
  });
  if (options.wait !== "none") await app.waitFor("id:list");
  return { app, stand, opened, copied, checks, opens };
}

export type ListApp = Awaited<ReturnType<typeof openList>>["app"];

/** The row IDs of `ids` that show, top to bottom. */
export function shownIds(app: ListApp, ids: readonly string[]): string[] {
  return ids
    .filter((id) => app.shows(`id:row:${id}`))
    .sort((a, b) => (app.layout(`id:row:${a}`)?.y ?? 0) - (app.layout(`id:row:${b}`)?.y ?? 0));
}

/** The ID of the selected row among `ids`, or `null`. */
export function selected(app: ListApp, ids: readonly string[]): string | null {
  return ids.find((id) => app.shows(`id:row:${id}`) && app.accessibility(`id:row:${id}`)?.selected === true) ?? null;
}

/** A promise that a test settles by hand. */
export function hold<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((ok, bad) => {
    resolve = ok;
    reject = bad;
  });
  return { promise, resolve, reject };
}
