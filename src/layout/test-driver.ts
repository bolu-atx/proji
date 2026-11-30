// What the layout tests share: opening the test app and reading its state. The test app and the
// real app use the same `AppLayout`.

import { expect, open } from "nsh/test";

/** The two window sizes of the visual check. Without `platform`, NSH tests run as a phone. */
export const LARGE = { platform: "macos", width: 1280, height: 800 } as const;
export const SMALL = { platform: "macos", width: 1000, height: 640 } as const;

export type TestApp = Awaited<ReturnType<typeof ready>>;

/** Opens the test app (or another app of this folder) and waits until it is ready. `keys` replaces
 * the keys of actions, by ID: the palette, the help, the hints and the tooltips read the list. */
export async function ready(
  options: {
    size?: typeof LARGE | typeof SMALL;
    colorScheme?: "light" | "dark";
    storage?: Record<string, string>;
    keys?: Record<string, string[]>;
    /** The app, relative to the test file. */
    path?: string;
    /** Whether to wait for the sidebar to show (default). The sidebar does not show until its saved
     * choice is read, so a test that expects it hidden says `"any"` and checks with a real wait. */
    sidebar?: "shown" | "any";
  } = {},
) {
  const app = await open(options.path ?? "./test-app.tsx", {
    ...(options.size ?? LARGE),
    colorScheme: options.colorScheme ?? "light",
    ...(options.storage ? { storage: options.storage } : {}),
    host: { params: { keys: options.keys ?? {} } },
  });
  await app.waitFor("id:view-name");
  await app.waitFor("id:hint-bar");
  if (options.sidebar !== "any") await app.waitUntil(() => paneShows(app, "sidebar"));
  return app;
}

/** The frame of a view, or a failed test if it is not there. */
export function frame(app: TestApp, testID: string) {
  const layout = app.layout(`id:${testID}`);
  if (layout === null) throw new Error(`no view with the test ID "${testID}"`);
  return layout;
}

/** The ID of the action or control that ran last, or "none". */
export const lastRun = (app: TestApp) => app.texts().find((t) => t.startsWith("last: "))?.slice("last: ".length);

/** The view that shows, or "none". */
export const viewName = (app: TestApp) => app.texts().find((t) => t.startsWith("view: "))?.slice("view: ".length);

/** Whether a pane takes space. A hidden pane has no frame, or a frame of no width. */
export function paneShows(app: TestApp, pane: string) {
  const layout = app.layout(`id:pane:${pane}`);
  return layout !== null && layout.width > 0 && !layout.hidden;
}

/** Whether two sizes are the same, to a point: layout rounds. */
export function near(actual: number, expected: number) {
  expect(Math.abs(actual - expected)).toBeLessThanOrEqual(1);
}

/** The action context that the hint bar shows: the pane action that has a hint is the focused
 * pane's. `global` is the sidebar's or the main area's with no view (the sidebar has `pane.wider`,
 * which only a resizable pane offers). `sidebar` tells the sidebar apart from the main area. */
export function where(app: TestApp): "list" | "planning" | "sprint" | "timeline" | "details" | "sidebar" | "global" {
  for (const pane of ["list", "planning", "sprint", "timeline", "details"] as const) {
    if (app.shows(`id:hint:${pane}.next`)) return pane;
  }
  // The hint of the sidebar can be clipped by the hint bar in a narrow window: the test app also says where the focus is.
  return app.texts().includes("focus: sidebar") || app.shows("id:hint:pane.wider") ? "sidebar" : "global";
}
