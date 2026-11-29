// The only way for a test to open the real App.tsx. The real app runs `Setup.check()` when it starts,
// which can read the user's settings, run their `token_command`, read their credentials.json (the token file) and call their
// Jira site. This helper replaces `Setup.check` with a stand-in, so a test never does that. If the
// stand-in cannot be set, `open` rejects (NSH does that for an option that a target cannot honor).
// `scripts/check-app-opens.py` fails the gate for any other file that opens the real App.tsx.

import { open } from "nsh/test";
import type { Report } from "jira";

import { goodReport } from "./sample-reports";

/** Replaces `Setup.check`. It may resolve late, reject, or count its calls. */
export type CheckStandIn = () => Promise<Report>;

/** Opens the real app in a macOS window of the given size, with `Setup.check` replaced. `entry` is
 * the path to App.tsx from the test file. The stand-in defaults to a good setup. */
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
  } = {},
) {
  const check: CheckStandIn = options.check ?? (() => Promise.resolve(goodReport()));
  return open(entry, {
    platform: "macos",
    width: options.width ?? 1280,
    height: options.height ?? 800,
    ...(options.colorScheme ? { colorScheme: options.colorScheme } : {}),
    ...(options.storage ? { storage: options.storage } : {}),
    ...(options.clock ? { clock: {} } : {}),
    // Only `Setup.check` is replaced. The other members of `jira` stay real.
    modules: { jira: { "Setup.check": check } } as never,
  });
}
