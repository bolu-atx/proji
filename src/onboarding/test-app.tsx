// A test-only app that shows the onboarding screen. `App.tsx` never imports it. With the host
// parameter `real` it uses the real `Onboarding.open()` (the end-to-end tests do, from
// tests/e2e). Otherwise it uses `fake-controls.ts`: made-up data and a fake token that is never
// stored, so that a macOS window can show every step and a headless test can script every answer.
// Both use the real texts and links of `Onboarding.copy()`.

import { host, mount, openUrl, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Onboarding } from "jira";

import { MIN_WINDOW } from "../layout/sizes";
import "../ui/fonts";
import { bindShortcuts } from "../shortcuts/bind";
import { fakeControls, scenarioFrom } from "./fake-controls";
import { onboardingActions, ONBOARDING_LAYER } from "./onboarding-actions";
import { OnboardingScreen } from "./screen";
import { createOnboarding } from "./state";

/** What the app was told by the screen, as one line of text for the tests. */
const outcome = signal("none");
/** The calls of the stand-in, for the tests. Empty with the real Rust code. */
const record = signal("");

function Screen() {
  const real = host.params["real"] === true;
  const fake = real ? null : fakeControls(scenarioFrom((name) => host.params[name]));
  const controls = fake ?? Onboarding.open();
  const withCancel = host.params["cancel"] !== false;
  const onboarding = createOnboarding({
    controls,
    copy: Onboarding.copy(),
    openLink: openUrl,
    onDone: (result) => outcome.set(`done: ${result.title}`),
    onCancel: withCancel ? () => outcome.set("cancelled") : undefined,
    initial: { site: typeof host.params["site"] === "string" ? host.params["site"] : "", email: typeof host.params["email"] === "string" ? host.params["email"] : "" },
  });
  bindShortcuts({ actions: onboardingActions(onboarding), context: () => "dialog", layer: () => ONBOARDING_LAYER });
  if (fake !== null) setInterval(() => record.set(fake.calls()), 50);
  return (
    <View testID="root" class="flex-1 bg-background">
      <View class="h-9" />
      <OnboardingScreen onboarding={onboarding} />
      {/* The outcome shows as a line of its own: a hidden view has no accessibility entry and is
        not in the texts, so a test could not read it. This app is test-only. */}
      <Text testID="outcome" class="px-4 py-2 text-xs text-muted-foreground">{outcome()}</Text>
      {/* The same for the calls: 1 point high, so that it takes no room from the screen. */}
      <View class="h-px overflow-hidden">
        <Text testID="record" class="text-[1px] leading-[1px]">{record()}</Text>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <Screen />}
  </Window>
));
