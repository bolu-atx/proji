// Shared by the tests. Every test opens the probe through this file, so that
// no test can reach the real keychain: the token members of `Probe` are always
// replaced by a fake that keeps its state in the test.

import { open } from "nsh/test";

/** The `open` options every probe test uses. */
export const WINDOW = { platform: "macos", width: 1280, height: 800 } as const;

/** What the fake keychain entry holds. Distinct on purpose: tests search the
 * UI and NSH Storage for exactly this text. */
export const FAKE_ENTRY_VALUE = "fake-entry-VALUE-7f3a91";

/** A fake keychain entry. `value` is what the entry holds, `calls` what ran. */
export function fakeKeychain() {
  const state = { value: null as string | null, calls: [] as string[] };
  const members = {
    "Probe.saveToken": async () => {
      state.calls.push("save");
      state.value = FAKE_ENTRY_VALUE;
    },
    "Probe.checkToken": async () => {
      state.calls.push("check");
      return state.value === null ? "missing" : "matches";
    },
    "Probe.cleanToken": async () => {
      state.calls.push("clean");
      const had = state.value !== null;
      state.value = null;
      return had;
    },
  };
  return { state, members };
}

/** The probe with every Rust member replaced. Nothing touches a folder. */
export async function openFake(options: { colorScheme?: "light" | "dark"; clock?: boolean } = {}) {
  const keychain = fakeKeychain();
  const app = await open("./App.tsx", {
    ...WINDOW,
    colorScheme: options.colorScheme ?? "light",
    clock: options.clock ? {} : null,
    modules: {
      probe: {
        "Probe.build": "rust-build-1",
        "Probe.folders": async () => ({ dataDir: "/fake/data", configDir: "/fake/config" }),
        "Probe.saveValue": async () => {},
        "Probe.readValue": async () => null,
        ...keychain.members,
      },
    },
  });
  return { app, keychain };
}

/** The probe with its real folders, SQLite and Rust code. PROJI_DATA_DIR and
 * PROJI_CONFIG_DIR come from the environment of `nsh test`: ./scripts/verify.sh
 * points them at temporary folders. Only the keychain is faked. */
export async function openReal(
  options: { colorScheme?: "light" | "dark"; failToken?: boolean } = {},
) {
  const keychain = fakeKeychain();
  if (options.failToken) {
    keychain.members["Probe.checkToken"] = async () => {
      throw new Error("keychain access denied");
    };
  }
  const app = await open("./App.tsx", {
    ...WINDOW,
    colorScheme: options.colorScheme ?? "light",
    modules: { probe: keychain.members },
  });
  return { app, keychain };
}
