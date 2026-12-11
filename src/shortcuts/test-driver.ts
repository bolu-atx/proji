// What the shortcut tests share: opening the test app and reading its state.

import { open } from "nsh/test";

/** The macOS window that every test uses. Without it, NSH tests run as a phone. */
export const WINDOW = { platform: "macos", width: 1280, height: 800 } as const;

export type TestApp = Awaited<ReturnType<typeof ready>>;

/** Opens the test app and waits until it is ready. `keys` replaces the keys of actions, by ID. */
export async function ready(
  options: {
    keys?: Record<string, string[]>;
    storage?: Record<string, string>;
    clock?: boolean;
    colorScheme?: "light" | "dark";
    /** The test app, relative to the test file. */
    path?: string;
    /** Stand-ins for native module members, as `open`'s `modules`. */
    modules?: Record<string, Record<string, unknown>>;
    /** Wait for the hint bar. Turn it off when the saved choice hides it. */
    bar?: boolean;
    /** The system-wide keys (story 6.9) that the stand-in for macOS refuses. */
    refuse?: string[];
  } = {},
) {
  const app = await open(options.path ?? "./test-app.tsx", {
    ...WINDOW,
    clock: options.clock === false ? null : {},
    colorScheme: options.colorScheme ?? "light",
    ...(options.storage ? { storage: options.storage } : {}),
    ...(options.modules ? { modules: options.modules as never } : {}),
    host: { params: { keys: options.keys ?? {}, refuse: options.refuse ?? [] } },
  });
  await app.waitFor("id:last-run");
  if (options.bar !== false) await app.waitFor("id:hint-bar");
  return app;
}

/** The ID of the action that ran last, or "none". */
export const last = (app: TestApp) => app.texts().find((t) => t === "none" || /^[a-z]+\.[a-zA-Z]+$/.test(t));

/** How many actions ran. */
export const count = (app: TestApp) => Number(app.texts().find((t) => /^\d+$/.test(t)));

/** Whether a sequence waits for its next key. */
export const sequenceOpen = (app: TestApp) => app.shows("id:sequence-hints");
