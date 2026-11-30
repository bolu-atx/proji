// How the saved sidebar choice loads: a slow read, a failed read, a read that ends after the limit,
// a toggle during the read, and focus. NONE OF THESE TESTS HAVE BEEN RUN. They replace `Storage.getItem`
// with `open`'s `modules` (as docs/nsh.md notes for `setItem`) and use the test clock. Whether a
// promise made in the test file settles the app's `await` the same way is the first thing to
// check when they run.

import { expect, open, test } from "nsh/test";

import { LARGE, paneShows, where } from "./test-driver";

/** The read limit of `sidebar-choice.ts` (`READ_LIMIT_MS`), a little over. */
const AFTER_LIMIT = 350;

type Mode = "slow" | "fast" | "fail";

/** Opens the test app. A fast or failing read is a stand-in for `Storage.getItem`; a slow one waits until `release()`. */
async function openWith(mode: Mode, saved: Record<string, string>) {
  const getItem = (key: string): Promise<string | null> =>
    mode === "fail" ? Promise.reject(new Error("storage is broken")) : Promise.resolve(saved[key] ?? null);
  // A slow read waits inside the app (`host.params.slowRead`): `open` awaits a stand-in's answer, so a held one never lets it return.
  const app = await open("./test-app.tsx", {
    ...LARGE,
    clock: {},
    ...(mode === "slow" ? { host: { params: { slowRead: saved } } } : { modules: { nsh: { "Storage.getItem": getItem } } as never }),
  });
  await app.waitFor("id:hint-bar");
  return { app, release: () => app.host.send("storage.release", {}) };
}

test("while the read is slow the sidebar does not show, and a saved hidden choice never shows it", async () => {
  const { app, release } = await openWith("slow", { "sidebar.none": "hidden" });
  expect(paneShows(app, "sidebar")).toBe(false);
  await app.clock!.runFor(100);
  expect(paneShows(app, "sidebar")).toBe(false);
  await release();
  await app.clock!.runFor(50);
  expect(paneShows(app, "sidebar")).toBe(false);
  await app.clock!.runFor(AFTER_LIMIT);
  expect(paneShows(app, "sidebar")).toBe(false);
});

test("a slow read that finds no hidden choice shows the sidebar when it ends", async () => {
  const { app, release } = await openWith("slow", {});
  expect(paneShows(app, "sidebar")).toBe(false);
  await release();
  await app.waitUntil(() => paneShows(app, "sidebar"));
});

test("a failed read shows the sidebar", async () => {
  const { app } = await openWith("fail", { "sidebar.none": "hidden" });
  await app.waitUntil(() => paneShows(app, "sidebar"));
});

test("a read that ends after the limit changes nothing, and does not move the focus", async () => {
  const { app, release } = await openWith("slow", { "sidebar.none": "hidden" });
  await app.clock!.runFor(AFTER_LIMIT);
  expect(paneShows(app, "sidebar")).toBe(true); // the limit showed it by default
  await app.keyboard.press("shift+f6");
  expect(where(app)).toBe("sidebar");
  await release(); // the late read says "hidden"
  await app.clock!.runFor(100);
  expect(paneShows(app, "sidebar")).toBe(true);
  expect(where(app)).toBe("sidebar");
});

test("a toggle during the read wins over the saved value", async () => {
  const { app, release } = await openWith("slow", { "sidebar.none": "hidden" });
  expect(paneShows(app, "sidebar")).toBe(false);
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => paneShows(app, "sidebar"));
  await release();
  await app.clock!.runFor(100);
  expect(paneShows(app, "sidebar")).toBe(true);
  expect(app.storage()).toEqual({ "sidebar.none": "shown" });
});

test("a read that ends in time hides the sidebar without moving the focus", async () => {
  const { app, release } = await openWith("slow", { "sidebar.none": "hidden" });
  await release();
  await app.clock!.runFor(50);
  expect(paneShows(app, "sidebar")).toBe(false);
  expect(where(app)).toBe("global"); // the main area, with no view
});

test("hiding the focused sidebar with the toggle moves the focus to the main area", async () => {
  const { app } = await openWith("fast", {});
  await app.waitUntil(() => paneShows(app, "sidebar"));
  await app.keyboard.press("shift+f6");
  expect(where(app)).toBe("sidebar");
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  await app.keyboard.press("f6");
  expect(where(app)).toBe("details"); // the focus was in the main area
});

test("switching to a view whose sidebar is hidden moves the focus out of the sidebar", async () => {
  const { app } = await openWith("fast", { "sidebar.issues": "hidden" });
  await app.waitUntil(() => paneShows(app, "sidebar"));
  await app.keyboard.press("shift+f6");
  expect(where(app)).toBe("sidebar");
  await app.keyboard.press("mod+1");
  await app.waitUntil(() => !paneShows(app, "sidebar"));
  await app.waitUntil(() => where(app) === "list");
});
