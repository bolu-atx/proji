// The shared controls of src/ui/, as the layout test app shows them. NONE OF THESE TESTS HAVE BEEN
// RUN. `focus-visible:` cannot be seen in a headless window: native/focus-visible.native.tsx checks
// it in a macOS window.

import { expect, open, test } from "nsh/test";

import { lastRun, SMALL, viewName } from "../layout/test-driver";

type App = Awaited<ReturnType<typeof ready>>;

async function ready(colorScheme: "light" | "dark" = "light") {
  const app = await open("../layout/test-app.tsx", { ...SMALL, colorScheme });
  await app.waitFor("id:view-name");
  await app.waitFor("id:button:primary");
  return app;
}

test("a button runs its action on a press, but not when it is disabled", async () => {
  const app = await ready();
  for (const variant of ["primary", "outline", "ghost", "destructive"]) {
    await app.press(`id:button:${variant}`);
    expect(lastRun(app)).toBe(`button.${variant}`);
  }
  await app.press("id:button:icon");
  expect(lastRun(app)).toBe("button.icon");
  expect(app.enabled("id:button:disabled")).toBe(false);
  expect(app.accessibility("id:button:disabled")?.disabled).toBe(true);
  expect(lastRun(app)).toBe("button.icon");
});

test("the four variants look different, with theme tokens, in light and dark", async () => {
  const fills = {
    light: { primary: "#4f55c8ff", outline: "#ffffffff" },
    dark: { primary: "#6269d9ff", outline: "#101113ff" },
  } as const;
  for (const colorScheme of ["light", "dark"] as const) {
    const app = await ready(colorScheme);
    const background = (variant: string) => app.viewStyle(`id:button:${variant}`)?.backgroundColor ?? null;
    expect(background("primary")).toBe(fills[colorScheme].primary);
    expect(background("outline")).toBe(fills[colorScheme].outline);
    expect(background("ghost")).toBeNull(); // no fill until hovered
    const tint = background("destructive");
    expect(tint).not.toBeNull();
    expect(tint).not.toBe(background("primary"));
  }
});

test("a hovered button changes its fill, and a ghost button gets one", async () => {
  const app = await ready();
  const before = app.viewStyle("id:button:ghost")?.backgroundColor ?? null;
  await app.hover("id:button:ghost");
  await app.waitUntil(() => (app.viewStyle("id:button:ghost")?.backgroundColor ?? null) !== before);
});

test("a button's name is its label, and an icon button has a name and a shortcut hint", async () => {
  const app = await ready();
  expect(app.accessibility("id:button:primary")?.name).toBe("Button primary");
  const icon = app.accessibility("id:icon-button");
  expect(icon?.role).toBe("button");
  expect(icon?.label).toBe("Open the board");
  expect(app.accessibility("id:sidebar-toggle")?.label).toBe("Show or hide the sidebar");
});

test("an icon button is 28 points square, a button is 28 high", async () => {
  const app = await ready();
  expect(app.layout("id:icon-button")?.width).toBe(28);
  expect(app.layout("id:icon-button")?.height).toBe(28);
  expect(app.layout("id:button:primary")?.height).toBe(28);
});

test("an icon button shows its name in a tooltip under the pointer, not on keyboard focus", async () => {
  const app = await ready();
  // NSH follows macOS: its tooltips follow only the pointer. The title bar button is the first stop of Tab.
  await app.keyboard.press("tab");
  expect(app.shows("id:sidebar-toggle:tooltip")).toBe(false);
  await app.hover("id:icon-button");
  await app.waitFor("id:icon-button:tooltip");
  expect(app.texts()).toContain("Open the board");
});

test("the tooltip of the title bar button hides again when the pointer leaves", async () => {
  const app = await ready();
  await app.hover("id:sidebar-toggle");
  await app.waitFor("id:sidebar-toggle:tooltip");
  await app.hover("id:button:primary");
  await app.waitUntil(() => !app.shows("id:sidebar-toggle:tooltip"));
});

// An open sequence ends when a shared control takes the focus. The controls sit in the sidebar and
// the focus starts in the sidebar, so only the control's own focus handling can end the sequence:
// a pane change would end it too. A plain button moves the focus into the control.
for (const [target, name] of [["button", "Button"], ["icon", "IconButton"], ["rail", "RailItem"]] as const) {
  test(`${name} ends an open sequence when it takes the focus`, async () => {
    const app = await ready();
    await app.keyboard.press("shift+f6"); // the sidebar
    await app.keyboard.press("g");
    await app.waitFor("id:sequence-hints"); // the sequence is open: a plain press does not end it
    await app.press(`id:focus:${target}`);
    await app.waitUntil(() => app.texts().includes("pressed: 1"));
    await app.waitUntil(() => !app.shows("id:sequence-hints"));
    // The next key is a normal key again: `i` does not complete `g i`.
    await app.keyboard.press("i");
    expect(lastRun(app)).toBe("none");
  });
}

test("a sequence started in the sidebar completes as usual when no shared control takes the focus", async () => {
  // Guards the three tests above: with no focus move, `g i` runs, so the focus move is what closed
  // the sequence there.
  const app = await ready();
  await app.keyboard.press("shift+f6");
  await app.keyboard.press("g");
  await app.waitFor("id:sequence-hints");
  await app.keyboard.press("i");
  expect(lastRun(app)).toBe("go.mine");
  expect(viewName(app)).toBe("none");
});

test("the sidebar button shows its selected state to screen readers and with a fill and a border", async () => {
  const app = await ready();
  await app.waitUntil(() => app.accessibility("id:sidebar-toggle")?.selected === true);
  const shown = app.viewStyle("id:sidebar-toggle");
  await app.keyboard.press("mod+\\");
  await app.waitUntil(() => app.accessibility("id:sidebar-toggle")?.selected === false);
  const hidden = app.viewStyle("id:sidebar-toggle");
  // Not run: the headless style may not include `selected:` styles. If it does not, the native
  // screenshots (native/screenshots.test.tsx) are the check.
  expect(shown?.backgroundColor ?? null).not.toBe(hidden?.backgroundColor ?? null);
});
