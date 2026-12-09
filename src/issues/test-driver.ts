// Issue-list test setup: bridge clients use the test-only IssuesApp entry; tests of startup
// still use the real App.tsx through openRealApp.

import { open, type App } from "nsh/test";
import type { Report } from "jira";

import { openRealApp } from "../setup/open-app";
import { goodReport } from "../setup/sample-reports";
import type { StandInClient } from "./bridge-client";
import { createStandIn } from "./stand-in";

export type StandIn = ReturnType<typeof createStandIn>;
/** Either stand-in: one in the test (`createStandIn`), or one in the app (`createStandInClient`). */
export type ListStandIn = StandIn | StandInClient;

const isBridge = (stand: ListStandIn): stand is StandInClient => "bridge" in stand;

/** What `openList` gives back: the open app, the test's stand-in, and what the window asked for. */
export interface Opened<Stand extends ListStandIn> {
  app: App;
  stand: Stand;
  opened: string[];
  copied: string[];
  checks: { calls: number };
  opens: { calls: number };
}

/** What `openList` takes: the stand-in and the window. */
export interface ListOptions {
  stand?: ListStandIn;
  width?: number;
  height?: number;
  colorScheme?: "light" | "dark";
  storage?: Record<string, string>;
  openOk?: boolean;
  copyOk?: boolean;
  check?: () => Promise<Report>;
  /** A manual clock (`app.clock`): for checks of a time limit, which a slow machine must not change. */
  clock?: boolean;
  /** Wait for this selector (`id:list` by default). `"none"` returns at once. */
  wait?: string;
}

/** Opens IssuesApp for a bridge client, or the real app for a test-side session. `open` records the addresses that "Open in Jira" asked
 * for, `copied` the texts that "Copy issue key" wrote, `checks` counts the setup checks. Nothing opens a
 * browser, touches the clipboard, reads the settings file or opens a database. The same stand-in comes
 * back: the bridge one (`StandInClient`) or the plain one. */
export function openList(options: ListOptions & { stand: StandInClient }): Promise<Opened<StandInClient>>;
export function openList(options?: Omit<ListOptions, "stand"> & { stand?: StandIn }): Promise<Opened<StandIn>>;
export async function openList(options: ListOptions = {}): Promise<Opened<StandIn> | Opened<StandInClient>> {
  const stand: ListStandIn = options.stand ?? createStandIn();
  const opened: string[] = [];
  const copied: string[] = [];
  const checks = { calls: 0 };
  const opens = { calls: 0 };
  const issueUrl = (key: string) => Promise.resolve(`https://example.test/browse/${key}`);
  const openUrl = (url: string) => {
    opened.push(url);
    return Promise.resolve({ opened: options.openOk !== false });
  };
  const writeText = (text: string) => {
    copied.push(text);
    return Promise.resolve(options.copyOk === false ? "failed" : "written");
  };
  if (isBridge(stand)) {
    // The stand-in lives in the app: only plain data and named commands cross the host channel.
    // The test app holds `IssuesApp`, the test-only window that can carry a session through the bridge.
    // The path is relative to the test file, as `open` takes it: every test file that uses `openList`
    // sits in a folder of `src/`, two levels down. It never names `App.tsx`.
    const app: App = await open("../../src/issues/test-app.tsx", {
      platform: "macos",
      width: options.width ?? 1280,
      height: options.height ?? 800,
      ...(options.colorScheme ? { colorScheme: options.colorScheme } : {}),
      ...(options.clock ? { clock: {} } : {}),
      ...(options.storage ? { storage: options.storage } : {}),
      host: { params: { bridge: true, scenario: "list", stand: stand.data } },
      modules: {
        jira: { "Views.issueUrl": issueUrl },
        nsh: { ...stand.channel(), openUrl, "Clipboard.writeText": writeText },
      } as never,
    });
    stand.attach(app);
    opens.calls++;
    if (options.wait !== "none") await app.waitFor(options.wait ?? "id:list");
    return { app, stand: stand as StandInClient, opened, copied, checks, opens };
  }
  // SAFETY: `isBridge` returned false, so this stand-in is the plain one (it has `session`).
  const plain = stand as unknown as StandIn;
  const app = await openRealApp("../../App.tsx", {
    width: options.width,
    height: options.height,
    colorScheme: options.colorScheme,
    clock: options.clock,
    storage: options.storage,
    library: () => {
      opens.calls++;
      return Promise.resolve(plain.session);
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
  if (options.wait !== "none") await app.waitFor(options.wait ?? "id:list");
  return { app, stand: plain, opened, copied, checks, opens };
}

export type ListApp = Opened<StandIn>["app"];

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
