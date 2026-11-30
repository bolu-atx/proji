import { Text, untracked, View } from "nsh";

import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import { LinkButton } from "../ui/link-button";
import { TextField } from "../ui/text-field";
import { Actions, Callout, Heading, Notes, StepCount } from "./parts";
import type { Field, Onboarding } from "./state";

/** The first screen: a welcome, how to get a token, and the site, email and token. */
export function ConnectStep(props: { onboarding: Onboarding }) {
  const state = props.onboarding;
  const copy = state.copy;
  // The field that gets the focus when the screen shows: the one with an error, else the first.
  const first: Field = untracked(() => state.problemField() ?? (state.submitted() ? firstWrong(state) : "site"));
  // An error is shown after a problem from Rust, or after the person pressed Continue.
  const fieldError = (field: Field): string | null => {
    const problem = state.problem();
    if (problem !== null && state.problemField() === field) return `${problem.title}. ${problem.fix}`; // the title says what went wrong
    if (!state.submitted()) return null;
    const form = state.form();
    if (field === "site") return form.site.ok ? null : form.site.text;
    if (field === "email") return form.emailError ?? null;
    return form.tokenError ?? null;
  };
  return (
    <View class="gap-5">
      <View class="gap-3">
        <View class="size-9 items-center justify-center rounded-lg bg-primary">
          <Icon name="list-checks" tone="primary" />
        </View>
        <StepCount step="connect" />
        <Heading title={copy.welcomeTitle} lead={copy.welcomeLead} />
      </View>

      <View testID="onboarding-how" class="gap-3 border-t border-border pt-4">
        <Text role="header" class="text-[13px] font-medium leading-5 text-foreground">{copy.stepsTitle}</Text>
        <View class="gap-2">
          <Each of={copy.steps.map((text, index) => ({ text, index }))} key={(entry) => entry.index}>
            {(entry) => (
              <View class="flex-row items-start gap-2">
                <View class="mt-0.5 size-5 items-center justify-center rounded-full border border-input">
                  <Text class="text-[11px] leading-4 text-muted-foreground">{String(entry().index + 1)}</Text>
                </View>
                <Text class="flex-1 text-[13px] leading-5 text-foreground">{entry().text}</Text>
              </View>
            )}
          </Each>
        </View>
        <View class="flex-row flex-wrap gap-x-6 gap-y-2">
          <Each of={copy.links} key={(link) => link.url}>
            {(link) => (
              <LinkButton
                testID={`onboarding-link-${link().label === copy.links[0]?.label ? "token" : "help"}`}
                label={link().label}
                url={link().url}
                onPress={() => void state.openLink(link().url)}
              />
            )}
          </Each>
        </View>
        <If when={state.linkFailed()}>
          <Text testID="onboarding-link-failed" class="text-xs leading-4 text-muted-foreground">
            The browser did not open. Copy the address above instead.
          </Text>
        </If>
        <Notes testID="onboarding-notes" items={[copy.expiryNote, copy.storageNote]} />
      </View>

      <Callout notice={state.problemField() === null ? state.problem() : null} />

      <View testID="onboarding-form" class="gap-3 border-t border-border pt-4">
        <TextField
          testID="onboarding-site"
          label={copy.siteLabel}
          value={state.site()}
          placeholder={copy.sitePlaceholder}
          onChange={state.setSite}
          onSubmit={state.next}
          autoFocus={first === "site"}
          help={siteHelp(state)}
          error={fieldError("site")}
        />
        <TextField
          testID="onboarding-email"
          label={copy.emailLabel}
          value={state.email()}
          placeholder={copy.emailPlaceholder}
          onChange={state.setEmail}
          onSubmit={state.next}
          autoFocus={first === "email"}
          help={copy.emailHelp}
          error={fieldError("email")}
        />
        <TextField
          testID="onboarding-token"
          label={copy.tokenLabel}
          value={state.token()}
          masked
          placeholder={state.held() ? "••••••••" : undefined}
          onChange={state.setToken}
          onSubmit={state.next}
          autoFocus={first === "token"}
          help={state.held() ? copy.tokenHeldHelp : copy.tokenHelp}
          error={fieldError("token")}
        />
      </View>

      <View class="flex-row items-center justify-between gap-2">
        <View>
          <If when={state.hasCancel}>
            <Button testID="onboarding-cancel" label="Not now" variant="ghost" onPress={() => state.cancel()} />
          </If>
        </View>
        <View class="flex-1">
          <Actions
            onboarding={state}
            primary="Continue"
            reason={state.form().ok ? null : (state.form().blocked ?? null)}
            onPrimary={state.next}
          />
        </View>
      </View>
    </View>
  );
}

/** The help under the site field: which address proji will use (Rust), else the fixed help. */
function siteHelp(state: Onboarding): string {
  const site = state.form().site;
  if (state.site().trim() === "") return state.copy.siteHelp;
  return site.notice ? `${site.text}. ${site.notice}` : site.text;
}

/** The first field whose check failed, for the focus after Continue. */
function firstWrong(state: Onboarding): Field {
  const form = state.form();
  if (!form.site.ok) return "site";
  if (form.emailError) return "email";
  return "token";
}
