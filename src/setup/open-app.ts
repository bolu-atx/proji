// The only way for a test to open the real App.tsx. The real app now opens the user's real issue
// database (`Library.open`), can start a real sync, can run the setup check (`Setup.check`), reads the
// settings to decide on first-run onboarding (`Onboarding.status`) and can save settings and a token
// (`Onboarding.open`). Those can read the user's settings, run their `token_command`, read and write their
// credentials.json (the token file), open their database and call their Jira site. "Open in Jira" can open
// a real browser, reads the settings file for the site, and "Copy issue key" writes the real clipboard.
// This helper replaces ALL SEVEN with stand-ins (five `jira` members and two `nsh` exports), so a test never
// does any of that. If a stand-in cannot be set, `open` rejects (NSH does that for an option that a target
// cannot honor). `scripts/check-app-opens.py` fails the gate for any other file that opens the real
// App.tsx, and for this file if its `modules` leave out any of the seven. A second protection:
// `scripts/safe-env.sh`. Only the end-to-end tests that scripts/e2e/run.sh starts use the real ones.

import { open } from "nsh/test";
import type { Report, Status } from "jira";

import type { SessionLike } from "../issues/issues-state";
import { closedStandIn } from "../issues/stand-in";
import type { OnboardingControls } from "../onboarding/controls";
import { fakeControls } from "../onboarding/fake-controls";
import { goodReport } from "./sample-reports";

/** Replaces `Setup.check`. It may resolve late, reject, or count its calls. */
export type CheckStandIn = () => Promise<Report>;
/** Replaces `Library.open`. It gives the window's session: a stand-in from `src/issues/stand-in.ts`. */
export type LibraryStandIn = () => Promise<SessionLike>;
/** Replaces `Views.issueUrl`, which would read the user's settings file for the site. */
export type IssueUrlStandIn = (key: string) => Promise<string>;
/** Replaces `openUrl`: it records the address and opens nothing. */
export type OpenUrlStandIn = (url: string) => Promise<{ opened: boolean }>;
/** Replaces `Clipboard.writeText`: it records the text and touches no clipboard. */
export type WriteTextStandIn = (text: string) => Promise<"written" | "failed" | "requested">;

/** Replaces `Onboarding.status`. The default says `ready`, so the issue list shows. */
export type OnboardingStatusStandIn = () => Promise<Status>;
/** Replaces `Onboarding.open`. NSH gives a stand-in's result as a Promise, so the app calls `await Onboarding.open()`.
 * The default is a stand-in whose save touches no file (`src/onboarding/fake-controls.ts`). */
export type OnboardingOpenStandIn = () => Promise<OnboardingControls>;

/** The status that the default gives: set up, nothing to ask. */
export function readyStatus(): Status {
  return { needed: false, reason: "ready", title: "Jira is set up", message: "", localTest: true, canStartOver: false, site: null, email: null };
}

/** Opens the real app in a macOS window of the given size, with `Setup.check`, `Library.open`,
 * `Views.issueUrl`, `Onboarding.status`, `Onboarding.open`, `openUrl` and `Clipboard.writeText` replaced.
 * `entry` is the path to App.tsx from the test file. The defaults: a good setup check, a store that cannot
 * open (no config file, so the setup screen shows), a `ready` onboarding status, a harmless onboarding
 * session, and an `openUrl` and a clipboard that record nothing. */
export async function openRealApp(
  entry: string,
  options: {
    width?: number;
    height?: number;
    colorScheme?: "light" | "dark";
    storage?: Record<string, string>;
    /** A manual clock, for sequence and read timeouts. */
    clock?: boolean;
    check?: CheckStandIn;
    library?: LibraryStandIn;
    openUrl?: OpenUrlStandIn;
    writeText?: WriteTextStandIn;
    issueUrl?: IssueUrlStandIn;
    onboardingStatus?: OnboardingStatusStandIn;
    onboardingOpen?: OnboardingOpenStandIn;
  } = {},
) {
  const check: CheckStandIn = options.check ?? (() => Promise.resolve(goodReport()));
  const library: LibraryStandIn = options.library ?? (() => Promise.resolve(closedStandIn().session));
  const openUrl: OpenUrlStandIn = options.openUrl ?? (() => Promise.resolve({ opened: true }));
  const issueUrl: IssueUrlStandIn = options.issueUrl ?? ((key) => Promise.resolve(`https://example.test/browse/${key}`));
  const onboardingStatus: OnboardingStatusStandIn = options.onboardingStatus ?? (() => Promise.resolve(readyStatus()));
  const onboardingOpen: OnboardingOpenStandIn = options.onboardingOpen ?? (() => Promise.resolve(fakeControls()));
  const writeText: WriteTextStandIn = options.writeText ?? (() => Promise.resolve("written"));
  return open(entry, {
    platform: "macos",
    width: options.width ?? 1280,
    height: options.height ?? 800,
    ...(options.colorScheme ? { colorScheme: options.colorScheme } : {}),
    ...(options.storage ? { storage: options.storage } : {}),
    ...(options.clock ? { clock: {} } : {}),
    // Only these are replaced. The other members of `jira` stay real.
    modules: {
      jira: {
        "Setup.check": check,
        "Library.open": library,
        "Views.issueUrl": issueUrl,
        "Onboarding.status": onboardingStatus,
        "Onboarding.open": onboardingOpen,
      },
      nsh: { openUrl, "Clipboard.writeText": writeText },
    } as never,
  });
}
