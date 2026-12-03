// The Settings view (story 6.3). Rust writes every sentence; this draws them and handles input. It starts no
// request by itself: the lists, the check and the token check start from a press or an action.

import { Scroll, signal, Text, View } from "nsh";
import { Tab, Tabs } from "nsh/base";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { CheckboxRow } from "../ui/checkbox-row";
import { TextField } from "../ui/text-field";
import { RealSection } from "./real-section";
import { Fact, Live, Lines, ProblemBox, Section } from "./settings-parts";
import { tabAction } from "./settings-actions";
import { ShortcutsSection } from "./shortcuts-section";
import { TABS, type Settings } from "./settings-state";
import { DisconnectSection, DiscardPanel, TokenSection } from "./settings-token";

/** The progress word of what runs now. */
const WORDS: Record<string, string> = {
  loading: "Reading the settings…",
  choices: "Reading the projects and fields from Jira…",
  check: "Checking the settings with Jira…",
  save: "Saving the settings…",
  tokenCheck: "Checking the token with Jira…",
  tokenSave: "Saving the token…",
  plan: "Looking at the files…",
  disconnect: "Disconnecting…",
};

function ConnectionSection(props: { settings: Settings }) {
  const s = props.settings;
  return (
    <Section title="Connection" testID="settings-connection" first>
      <View class="gap-3">
        <Fact testID="settings-site" label="Jira site" value={s.view()?.site ?? ""} />
        <Fact testID="settings-email" label="Email" value={s.view()?.email ?? ""} />
        <If when={s.view()?.account}>{(name) => <Fact testID="settings-account" label="Account" value={name()} />}</If>
      </View>
      <Text testID="settings-identity-note" class="text-xs leading-4 text-muted-foreground">{s.copy()?.identityNote ?? ""}</Text>
    </Section>
  );
}

/** `typed` is the key that is not added yet. The screen holds it, so that it is still there after another tab. */
function ProjectsPart(props: { settings: Settings; shortcuts: Shortcuts; typed: string; onTyped: (text: string) => void }) {
  const s = props.settings;
  const add = () => {
    const key = props.typed.trim();
    if (key === "") return;
    props.onTyped("");
    if (!s.projects().includes(key)) s.toggleProject(key);
  };
  return (
    <View class="gap-2">
      <Text class="text-xs font-medium text-foreground">Projects</Text>
      <Text testID="settings-projects" class="text-[13px] leading-5 text-foreground">{s.projects().join(", ")}</Text>
      <If when={s.choices()}>
        {(list) => (
          <View testID="settings-project-list" role="group" accessibilityLabel="Projects of this Jira site" class="gap-1.5">
            <Each of={list().projects} key={(project) => project.key}>
              {(project) => (
                <CheckboxRow testID={`settings-project-${project().key}`} label={project().title} checked={s.projects().includes(project().key)} onChange={() => s.toggleProject(project().key)} />
              )}
            </Each>
            <Text class="text-xs leading-4 text-muted-foreground">{list().note}</Text>
          </View>
        )}
      </If>
      <View class="flex-row items-end gap-2">
        <View class="flex-1">
          <TextField
            testID="settings-add-project"
            label="Add a project by its key"
            value={props.typed}
            onChange={props.onTyped}
            onSubmit={add}
            autoFocus={s.place() === "projects"}
            help="For example APP. Press Return to add it. A project that you remove here leaves with the next full sync."
          />
        </View>
        <Button testID="settings-add-project-button" label="Add" onPress={add} disabled={!s.canEdit()} />
      </View>
      <View class="flex-row items-center gap-2">
        <Button testID="settings-load" label="Load projects and fields from Jira" disabled={!s.canEdit()} onPress={() => props.shortcuts.run("settings.loadChoices")} />
      </View>
    </View>
  );
}

function FieldPart(props: { settings: Settings }) {
  const s = props.settings;
  return (
    <View class="gap-2">
      <Text class="text-xs font-medium text-foreground">Start date field</Text>
      <Text testID="settings-field" class="text-[13px] leading-5 text-foreground">{s.field() === "" ? "None" : s.field()}</Text>
      <If when={s.choices()}>
        {(list) => (
          <View testID="settings-field-list" role="group" accessibilityLabel="Start date fields" class="gap-1.5">
            <CheckboxRow testID="settings-field-none" label="None" checked={s.field() === ""} onChange={() => s.setField("")} />
            <Each of={list().fields} key={(each) => each.id}>
              {(each) => <CheckboxRow testID={`settings-field-${each().id}`} label={each().title} checked={s.field() === each().id} onChange={() => s.setField(each().id)} />}
            </Each>
          </View>
        )}
      </If>
      <If when={s.choices() === null}>
        <Text class="text-xs leading-4 text-muted-foreground">Load the fields from Jira to choose another one. Two fields can have the same name, so each row shows its ID.</Text>
      </If>
    </View>
  );
}

function PeriodPart(props: { settings: Settings }) {
  const s = props.settings;
  return (
    <View class="gap-2">
      <TextField
        testID="settings-days"
        label="Keep closed issues for (days)"
        value={s.days()}
        onChange={s.setDays}
        autoFocus={s.place() === "closed"}
        help={s.view() === null ? undefined : `From ${s.view()?.closedMin} to ${s.view()?.closedMax} days. The default is ${s.view()?.closedDefault}.`}
      />
      <View testID="settings-days-choices" role="group" accessibilityLabel="Usual periods" class="flex-row flex-wrap gap-2">
        <Each of={s.view()?.closedChoices ?? []} key={(days) => days}>
          {(days) => <Button testID={`settings-days-${days()}`} label={`${days()} days`} onPress={() => s.setDays(String(days()))} disabled={!s.canEdit()} />}
        </Each>
      </View>
    </View>
  );
}

function ReviewPart(props: { settings: Settings; shortcuts: Shortcuts }) {
  const s = props.settings;
  return (
    <View class="gap-3">
      <View class="flex-row items-center gap-2">
        <Button testID="settings-check" label="Check with Jira" disabled={!s.canEdit()} onPress={() => props.shortcuts.run("settings.check")} />
        <Button testID="settings-save" label="Save settings" variant="primary" disabled={!s.canSave()} onPress={() => props.shortcuts.run("settings.save")} />
      </View>
      <If when={s.review()}>
        {(review) => (
          <View testID="settings-review" role="group" accessibilityLabel="What will change" class="gap-2 rounded-md border border-border p-3">
            <Lines testID="settings-review-lines" items={review().lines} />
            <If when={review().removal}>{(text) => <Text testID="settings-review-removal" class="text-[13px] leading-5 text-foreground">{text()}</Text>}</If>
            <If when={review().changed}>
              <Text testID="settings-review-rewrite" class="text-xs leading-4 text-muted-foreground">{review().rewrite}</Text>
            </If>
          </View>
        )}
      </If>
    </View>
  );
}

function PathsSection(props: { settings: Settings }) {
  const s = props.settings;
  return (
    <Section title="Files" testID="settings-files" first>
      <Fact testID="settings-config-path" label="Settings file" value={s.view()?.configPath ?? ""} />
      <Fact testID="settings-credentials-path" label="Token file" value={s.view()?.credentialsPath ?? ""} />
      <Fact testID="settings-data-path" label="Saved issues" value={s.view()?.dataPath ?? ""} />
    </Section>
  );
}

/** The tabs. The arrow keys, Home and End move between them. */
function TabBar(props: { settings: Settings; shortcuts: Shortcuts }) {
  const s = props.settings;
  return (
    <Tabs testID="settings-tabs" orientation="horizontal" accessibilityLabel="Kinds of settings" class="flex-row gap-1 border-b border-border" indicatorClass="bottom-0 h-[2px] bg-primary">
      <Each of={TABS} key={(tab) => tab.id}>
        {(tab) => (
          <Tab
            testID={`settings-tab-${tab().id}`}
            selected={s.tab() === tab().id}
            disabled={!s.canSwitch()}
            onPress={() => props.shortcuts.run(tabAction(tab().id))}
            class="group h-9 rounded-md focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50"
          >
            {/* The hover look ends above the line of the selected tab. */}
            <View class="h-7 justify-center rounded-md px-3 group-hover:bg-accent">
              <Text class={`text-[13px] font-medium ${s.tab() === tab().id ? "text-foreground" : "text-muted-foreground"}`}>{tab().title}</Text>
            </View>
          </Tab>
        )}
      </Each>
    </Tabs>
  );
}

/** The main area of the Settings view. `shortcuts` runs an action by its ID, as its key does. */
export function SettingsMain(props: { settings: Settings; shortcuts: Shortcuts }) {
  const s = props.settings;
  const typed = signal("");
  // The live regions are always there. With nothing to say they take no room.
  const says = () => s.busy() !== null || s.discarding() !== null || s.problem() !== null || s.message() !== null || s.view()?.blocked != null;
  return (
    <Scroll testID="settings-screen" role="region" accessibilityLabel="Settings" class="flex-1 bg-background" contentClass="items-center px-4 py-6">
      <View class="w-full max-w-xl">
        <View class="gap-1">
          <Text testID="settings-title" role="header" class="text-lg font-semibold leading-6 text-foreground">{s.copy()?.title ?? "Settings"}</Text>
          <Text testID="settings-offline" class="text-xs leading-4 text-muted-foreground">{s.copy()?.offlineNote ?? ""}</Text>
        </View>
        <View class={says() ? "gap-3 pt-5" : ""}>
          <Live testID="settings-busy" text={s.busy() === null ? null : (WORDS[s.busy() ?? ""] ?? null)} muted />
          <DiscardPanel settings={s} shortcuts={props.shortcuts} />
          <ProblemBox notice={s.problem()} />
          <Live testID="settings-message" text={s.message()} />
          <If when={s.view()?.blocked}>{(why) => <Text testID="settings-blocked" class="text-[13px] leading-5 text-foreground">{why()}</Text>}</If>
        </View>
        <If when={s.view() !== null && s.view()?.problem == null}>
          <View class="gap-5 pt-5">
            <TabBar settings={s} shortcuts={props.shortcuts} />
            <If when={s.tab() === "account"}>
              <View testID="settings-panel-account" class="gap-5">
                <ConnectionSection settings={s} />
                <TokenSection settings={s} shortcuts={props.shortcuts} />
                <DisconnectSection settings={s} shortcuts={props.shortcuts} />
              </View>
            </If>
            <If when={s.tab() === "sync"}>
              <View testID="settings-panel-sync">
                <Section title="What proji reads" testID="settings-scope" first>
                  <ProjectsPart settings={s} shortcuts={props.shortcuts} typed={typed()} onTyped={(text) => typed.set(text)} />
                  <FieldPart settings={s} />
                  <PeriodPart settings={s} />
                  <ReviewPart settings={s} shortcuts={props.shortcuts} />
                </Section>
              </View>
            </If>
            <If when={s.tab() === "changes"}>
              <RealSection real={s.real} shortcuts={props.shortcuts} />
            </If>
            <If when={s.tab() === "shortcuts"}>
              <ShortcutsSection shortcuts={props.shortcuts} />
            </If>
            <If when={s.tab() === "files"}>
              <PathsSection settings={s} />
            </If>
          </View>
        </If>
      </View>
    </Scroll>
  );
}
