// NOT IN THE GATE, and not run by the author. It takes screenshots of every onboarding step, with
// made-up data and a fake token that is never stored (src/onboarding/fake-controls.ts), at 1280x800
// and 1000x640, in light and dark. Its name has `.test.`, so `nsh test` finds it, but
// `scripts/verify.sh` skips `native/`. Run it from the repository root in a real macOS window,
// then look at every image:
//
//   nsh test --target macos native/onboarding.test.tsx
//
// The images go to `.nsh/shots/` (ignored by git). Look for the checks in docs/design.md, "Review",
// and for these: Inter, not the system font; the title and lead are the first things you read; the
// numbered steps line up; the two links look like links and show their address; every field has a
// visible outline when focused; an error has an icon and not only a color; long text wraps and no
// row is cut; the primary button is the only strong color; the disabled button says why.

import { expect, open, test } from "nsh/test";

const SIZES = [
  ["1280x800", 1280, 800],
  ["1000x640", 1000, 640],
] as const;

type Window = Awaited<ReturnType<typeof start>>;

async function start(params: Record<string, unknown>, width: number, height: number, colorScheme: "light" | "dark") {
  const window = await open("../src/onboarding/test-app.tsx", { host: { params } });
  // `setViewport` is required: without it a macOS test window is phone-sized (docs/verification.md).
  await window.setViewport(width, height);
  await window.setColorScheme(colorScheme);
  await window.waitFor("id:onboarding-site");
  return window;
}

async function shot(window: Window, name: string, tag: string) {
  const png = await window.screenshot(`.nsh/shots/onboarding-${name}-${tag}.png`);
  expect(png.length).toBeGreaterThan(1000);
}

const TOKEN = "FAKE-screenshot-token-not-real";

for (const [size, width, height] of SIZES) {
  for (const colorScheme of ["light", "dark"] as const) {
    const tag = `${size}-${colorScheme}`;

    test(`screenshots: onboarding, the whole flow, ${tag}`, async () => {
      const window = await start({}, width, height, colorScheme);
      await shot(window, "1-welcome", tag);
      expect(window.enabled("id:onboarding-next")).toBe(false); // and the reason shows
      expect(window.shows("id:onboarding-reason")).toBe(true);
      await window.type("id:onboarding-site", "acme");
      await window.keyboard.press("enter"); // errors on the other fields
      await shot(window, "2-errors", tag);
      await window.type("id:onboarding-email", "ada@acme.com");
      await window.type("id:onboarding-token", TOKEN);
      await shot(window, "3-filled", tag);
      await window.press("id:onboarding-next");
      await window.waitFor("id:onboarding-address");
      await shot(window, "4-confirm", tag);
      await window.press("id:onboarding-next");
      await window.waitFor("id:onboarding-projects");
      await shot(window, "5-projects", tag);
      await window.type("id:onboarding-filter", "p0");
      await window.press("id:onboarding-project-P01");
      await window.press("id:onboarding-project-P03");
      await shot(window, "6-projects-filtered", tag);
      await window.press("id:onboarding-next");
      await window.waitFor("id:onboarding-files");
      await shot(window, "7-review", tag);
      await window.press("id:onboarding-next");
      await window.waitFor("id:onboarding-saved");
      await shot(window, "8-ready", tag);
    });

    test(`screenshots: onboarding, a wrong token and a slow sign-in, ${tag}`, async () => {
      const window = await start({ connect: "unauthorized", connectMs: 1500 }, width, height, colorScheme);
      await window.type("id:onboarding-site", "acme");
      await window.type("id:onboarding-email", "ada@acme.com");
      await window.type("id:onboarding-token", TOKEN);
      await window.press("id:onboarding-next");
      await window.waitFor("id:onboarding-address");
      await window.press("id:onboarding-next");
      await window.waitFor("id:onboarding-progress");
      await shot(window, "9-signing-in", tag);
      await window.waitFor("id:onboarding-token-error");
      await shot(window, "10-wrong-token", tag);
    });

    test(`screenshots: onboarding, replacing files, long names and no projects, ${tag}`, async () => {
      const replace = await start({ review: "replace", projects: 60, names: "long" }, width, height, colorScheme);
      await replace.type("id:onboarding-site", "acme");
      await replace.type("id:onboarding-email", "ada@acme.com");
      await replace.type("id:onboarding-token", TOKEN);
      await replace.press("id:onboarding-next");
      await replace.press("id:onboarding-next");
      await replace.waitFor("id:onboarding-projects");
      await shot(replace, "11-long-names", tag);
      await replace.press("id:onboarding-project-P00");
      await replace.press("id:onboarding-next");
      await replace.waitFor("id:onboarding-files");
      await shot(replace, "12-replace-needs-a-yes", tag);
      await replace.press("id:onboarding-confirm-replace");
      await shot(replace, "13-replace-yes", tag);

      const none = await start({ list: "none" }, width, height, colorScheme);
      await none.type("id:onboarding-site", "acme");
      await none.type("id:onboarding-email", "ada@acme.com");
      await none.type("id:onboarding-token", TOKEN);
      await none.press("id:onboarding-next");
      await none.press("id:onboarding-next");
      await none.waitFor("id:onboarding-empty");
      await shot(none, "14-no-projects", tag);
    });
  }
}
