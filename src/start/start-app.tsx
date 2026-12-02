// The root of the app: it decides between first-run onboarding and the Issues view, and moves between
// them. Every Rust call comes in as a prop, so `App.tsx` stays small and a test replaces any of them.
//
// One of `OnboardingHost` and `IssuesApp` is mounted at a time. Each binds its own shortcuts and
// removes them when it unmounts, so the two never bind keys together. Between the phases the window
// shows its plain background.
//
// Startup, once: `status()` (no network). `notSetUp` shows onboarding. Any other answer, and a
// rejection, show the issues at once: saved issues are never hidden by a setup problem. `needsToken`
// switches to onboarding only when the issue list says that nothing is saved and a setup problem is
// in the way (`takeOver`), at most once for each launch. `brokenConfig` and `brokenToken` never start
// onboarding: the setup screen and the banner offer "Set up again" (the `setup.again` action).
// "Not now" goes to the issues and does not ask again in this launch. After a real save a NEW
// `IssuesApp` opens the saved issues and calls `startSyncing()`, like every start: the new session has no
// pause, and Rust runs a full sync at once if the projects or the start field changed (`kind::needs_full`).

import { cleanup, openUrl, signal, View } from "nsh";
import type { OnboardingCopy, Report, Status } from "jira";

import { IssuesApp } from "../issues/issues-app";
import type { SessionLike } from "../issues/issues-state";
import type { OnboardingControls } from "../onboarding/controls";
import { onboardingActions, ONBOARDING_LAYER } from "../onboarding/onboarding-actions";
import { OnboardingScreen } from "../onboarding/screen";
import { createOnboarding } from "../onboarding/state";
import { bindShortcuts } from "../shortcuts/bind";
import { AppTitleBar } from "../ui/title-bar";
import type { GuardClose } from "./close-guard";

type Phase = "checking" | "onboarding" | "issues";

interface Initial {
  site: string | null;
  email: string | null;
}

const fromStatus = (status: Status | null): Initial => ({ site: status?.site ?? null, email: status?.email ?? null });

/** Onboarding in the window. The session opens through an async call (a stand-in in a test gives a
 * Promise): if the window is gone when it answers, the session closes at once. */
function OnboardingHost(props: {
  open: () => Promise<OnboardingControls>;
  copy: () => OnboardingCopy;
  initial: Initial;
  onDone: () => void;
  onCancel: () => void;
}) {
  const controls = signal<OnboardingControls | null>(null);
  let gone = false;
  cleanup(() => {
    gone = true;
  });
  props.open().then(
    (opened) => {
      if (gone) opened.close();
      else controls.set(opened);
    },
    () => {
      if (!gone) props.onCancel(); // no session: back to the issues
    },
  );
  return (
    <View testID="root" class="flex-1 bg-background">
      <AppTitleBar />
      <If when={controls()}>
        {(opened) => <OnboardingBody controls={opened()} copy={props.copy} initial={props.initial} onDone={props.onDone} onCancel={props.onCancel} />}
      </If>
    </View>
  );
}

/** The onboarding state and its keys. `Esc` is a `dialog` action: it runs only in the layer. The typed token goes
 * only to `controls` (the `OnboardingSession`), inside `createOnboarding`. */
function OnboardingBody(props: {
  controls: OnboardingControls;
  copy: () => OnboardingCopy;
  initial: Initial;
  onDone: () => void;
  onCancel: () => void;
}) {
  const onboarding = createOnboarding({
    controls: props.controls,
    copy: props.copy(),
    openLink: openUrl,
    onDone: () => props.onDone(),
    onCancel: props.onCancel,
    initial: props.initial,
  });
  bindShortcuts({ actions: onboardingActions(onboarding), context: () => "dialog", layer: () => ONBOARDING_LAYER });
  return <OnboardingScreen onboarding={onboarding} />;
}

/** The app's root. `status` is `Onboarding.status`, `openOnboarding` is `async () => Onboarding.open()`, `copy` is
 * `Onboarding.copy`, `openLibrary` is `Library.open` behind
 * `inOrder` (`app-window.tsx`) and `check` is `Setup.check`. */
export function StartApp(props: {
  status: () => Promise<Status>;
  openOnboarding: () => Promise<OnboardingControls>;
  copy: () => OnboardingCopy;
  openLibrary: () => Promise<SessionLike>;
  check: () => Promise<Report>;
  /** Lets the issues ask before the window closes. The window itself gives it (`app-window.tsx`). */
  guardClose?: GuardClose;
}) {
  const phase = signal<Phase>("checking");
  // Plain values, read when a phase mounts. A phase never reads them again.
  let known: Status | null = null;
  let initial: Initial = fromStatus(null);
  let onboardingShown = false; // once shown in this launch, nothing starts it again by itself
  let gone = false;
  let reading = false;
  cleanup(() => {
    gone = true;
  });

  function showOnboarding(from: Initial) {
    initial = from;
    onboardingShown = true;
    phase.set("onboarding");
  }
  function showIssues() {
    phase.set("issues");
  }

  props.status().then(
    (status) => {
      if (gone) return;
      known = status;
      if (status.reason === "notSetUp") showOnboarding(fromStatus(status));
      else showIssues();
    },
    () => {
      if (!gone) showIssues(); // saved issues first, whatever went wrong
    },
  );

  /** The list says: nothing saved and a setup problem. With a missing token only, onboarding takes over, once. The
   * switch waits one tick, so that the list is not unmounted from inside its own effect. */
  function takeOver(): boolean {
    if (onboardingShown || known?.reason !== "needsToken") return false;
    onboardingShown = true;
    const from = fromStatus(known);
    void Promise.resolve().then(() => {
      if (!gone && phase() === "issues") showOnboarding(from);
    });
    return true;
  }

  /** Settings removed the connection (token, settings and saved issues). Onboarding opens in the same window, with empty
   * fields. The old session closes with the Issues view, and the next open waits for it (`inOrder`). */
  function disconnected() {
    known = null;
    showOnboarding(fromStatus(null));
  }

  /** "Set up again": reads the status again, so the site and email are current, then opens onboarding. It starts no check and no sync. */
  async function setUpAgain() {
    if (reading) return;
    reading = true;
    let now: Status | null = null;
    try {
      now = await props.status();
    } catch {
      now = null; // onboarding still opens, with empty fields
    }
    reading = false;
    if (gone || phase() !== "issues") return;
    known = now ?? known;
    showOnboarding(fromStatus(now));
  }

  return (
    <View class="flex-1">
      <If when={phase() === "onboarding"}>
        <OnboardingHost
          open={props.openOnboarding}
          copy={props.copy}
          initial={initial}
          onDone={() => showIssues()}
          onCancel={() => showIssues()}
        />
      </If>
      <If when={phase() === "issues"}>
        <IssuesApp open={props.openLibrary} check={props.check} onSetupAgain={() => void setUpAgain()} takeOver={takeOver} onDisconnected={disconnected} guardClose={props.guardClose} />
      </If>
      <If when={phase() === "checking"}>
        <View testID="root" class="flex-1 bg-background" />
      </If>
    </View>
  );
}
