// A test-only app that shows the Settings view with the stand-in of `sample-settings.ts` (made-up data, no
// Rust, no file, no token, no network). `App.tsx` never imports it. `host.params` pick what the stand-in does:
// `view` ok | test | env | broken; `review` ok | fail | slow | same; `choices` ok | fail; `checkToken` ok |
// fail | slow; `save` ok | fail | slow; `saveToken` ok | fail | slow; `disconnect` ok | fail | slow; `ms` the delay of
// a slow answer; `plan` ok | warn | changed (warnings in the Disconnect panel; `changed`: the warnings are other ones when it is
// confirmed); `place` closed | projects | token (where Settings opens). The tiny texts say what the
// app was told (`outcome`, `opened`) and what the stand-in was asked (`record`: a token is only its length).

import { host, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";

import { MIN_WINDOW } from "../layout/sizes";
import "../ui/fonts";
import { bindShortcuts } from "../shortcuts/bind";
import { createSettingsStandIn, failed, samplePlan, sampleReal, sampleReview, sampleSettings, type SettingsScript } from "./sample-settings";
import { settingsActions } from "./settings-actions";
import { SettingsMain } from "./settings-screen";
import { createSettings } from "./settings-state";

const outcome = signal("none");
const opened = signal("");
const record = signal("");

const param = (name: string): string => (typeof host.params[name] === "string" ? (host.params[name] as string) : "");
const ms = typeof host.params["ms"] === "number" ? (host.params["ms"] as number) : 300;
const later = <T,>(value: () => T): Promise<T> => new Promise((resolve) => setTimeout(() => resolve(value()), ms));

function script(): SettingsScript {
  const view = param("view");
  const out: SettingsScript = {};
  if (view === "test") out.view = () => sampleSettings({ localTest: true, blocked: "This is a test: JIRA_API_BASE is set. proji does not write any file, so nothing can be saved or removed.", tokenBlocked: "This is a test: JIRA_API_BASE is set.", disconnectBlocked: "This is a test: JIRA_API_BASE is set." });
  if (view === "env") out.view = () => sampleSettings({ tokenSource: "The environment variable JIRA_API_TOKEN. proji never shows or changes it.", tokenBlocked: "The token comes from the environment variable JIRA_API_TOKEN. proji does not change environment variables.", disconnectBlocked: "The environment variable JIRA_API_TOKEN is set." });
  if (view === "broken") out.view = () => sampleSettings({ problem: { code: "configInvalid", title: "The config file is not valid", fix: "Fix the TOML syntax in config.toml.", setting: null, project: null }, blocked: "config.toml cannot be used.", disconnectBlocked: "config.toml cannot be used." });
  const review = param("review");
  if (review === "fail") out.review = () => ({ ...sampleReview(), ok: false, problem: { code: "projectNotFound", title: "Project NOPE was not found", fix: "Check the key.", setting: "projects", project: "NOPE" }, lines: [], reviewId: 0 });
  if (review === "slow") out.review = () => later(() => sampleReview()) as never;
  if (review === "same") out.review = () => sampleReview({ changed: false, lines: ["Nothing changed."], fullSync: false, removal: null });
  if (param("choices") === "fail") out.choices = () => ({ stale: false, ok: false, problem: { code: "noNetwork", title: "Jira cannot be reached", fix: "Check your network connection.", setting: null, project: null }, projects: [], fields: [], note: "" });
  const token = param("checkToken");
  if (token === "fail") out.checkToken = () => ({ stale: false, ok: false, problem: { code: "forbidden", title: "This token belongs to another account", fix: "To connect another account, disconnect first, then set up again.", setting: "email", project: null }, text: "The token was not accepted, so nothing was changed." });
  if (token === "slow") out.checkToken = () => later(() => ({ stale: false, ok: true, problem: null, text: "Jira accepted the token for Ada Lovelace. It is not saved yet." })) as never;
  if (param("save") === "fail") out.save = () => failed("config.toml changed after you agreed", "Check the settings again.", "config.toml");
  if (param("save") === "slow") out.save = () => later(() => ({ stale: false, ok: true, problem: null, text: "Saved. The next sync is a full one." })) as never;
  if (param("saveToken") === "slow") out.saveToken = () => later(() => ({ stale: false, ok: true, problem: null, text: "The new token is saved. proji uses it for the next request." })) as never;
  if (param("saveToken") === "fail") out.saveToken = () => failed("credentials.json changed after you agreed", "Check the token again.", "credentials.json");
  if (param("disconnect") === "fail") out.disconnect = () => ({ done: false, problem: { code: "saveFailed", title: "Disconnect stopped part way", fix: "The saved issues could not be removed.", setting: null, project: null }, removed: [{ what: "The saved token (credentials.json)", path: "/made-up/credentials.json" }], left: [{ what: "The settings (config.toml)", path: "/made-up/config.toml" }], text: "Disconnect did not finish.", notes: [], plan: null });
  if (param("disconnect") === "slow") out.disconnect = () => later(() => ({ done: true, problem: null, removed: [], left: [], text: "The connection is removed.", notes: [], plan: null })) as never;
  // `real`: `on` changes are allowed already; `local` a test server, where nothing can be allowed.
  if (param("real") === "on") out.real = (request) => sampleReal(request, request.step !== "off");
  if (param("real") === "slow") out.real = (request) => (request.step === "allow" ? (later(() => sampleReal(request)) as never) : sampleReal(request));
  if (param("real") === "slowOff") out.real = (request) => (request.step === "off" ? (later(() => sampleReal(request, false)) as never) : sampleReal(request, true));
  // `lost`: the yes is saved, but the call fails. `file`: a slow yes, and every look reads what is saved at that moment.
  if (param("real") === "lost" || param("real") === "file") {
    let on = false;
    out.real = (request) => {
      if (request.step === "allow" && param("real") === "lost") {
        on = true;
        throw new Error("The call stopped.");
      }
      if (request.step === "allow") return later(() => sampleReal(request, (on = true))) as never;
      if (request.step === "off") on = false;
      return sampleReal(request, on);
    };
  }
  if (param("real") === "local") out.real = (request) => ({ ...sampleReal(request), canAllow: false, on: false, text: "A test server replaces Jira. Changes go there, and there is nothing to allow.", projects: [], review: null });
  const plan = param("plan");
  if (plan === "warn" || plan === "changed") out.plan = () => samplePlan({ warnings: WARNINGS, fingerprint: "fp-warn" });
  if (plan === "changed")
    out.disconnect = () => ({
      done: false,
      problem: { code: "confirmNeeded", title: "The warnings changed", fix: "What stays on this Mac is not what the panel showed. Read the new warnings, then confirm again. Nothing was stopped or removed.", setting: null, project: null },
      removed: [],
      left: [],
      text: "Nothing was removed.",
      notes: [],
      plan: samplePlan({ warnings: [...WARNINGS, "2 changes to Jira are still open."], fingerprint: "fp-new" }),
    });
  return out;
}

const WARNINGS = ["This Mac holds 1 comment draft that you have not sent.", "This work stays on this Mac in /made-up/changes-acme.sqlite. proji does not show it while it is disconnected."];

function Screen() {
  const stand = createSettingsStandIn(script());
  const settings = createSettings({
    session: () => stand.session,
    openLink: (url) => {
      opened.set(`${opened()}${url}\n`);
      return Promise.resolve({ opened: true });
    },
    onDisconnected: () => outcome.set("disconnected"),
  });
  const shortcuts = bindShortcuts({ actions: settingsActions(settings, { leaveTo: () => outcome.set("left") }), context: () => (settings.open() ? "settings" : "list"), layer: () => null });
  if (param("start") !== "closed") settings.show((param("place") || null) as never);
  setInterval(() => record.set(stand.calls.join("\n")), 50);
  return (
    <View testID="root" class="flex-1 bg-background">
      <View class="h-9" />
      <If when={settings.open()}>
        <SettingsMain settings={settings} shortcuts={shortcuts} />
      </If>
      {/* 1 point high, not 0: a view with no height is not in the texts, and then "it never ran" passes always. */}
      <View class="h-px flex-row overflow-hidden">
        <Text testID="outcome" class="text-[1px] leading-[1px]">{outcome()}</Text>
        <Text testID="opened" class="text-[1px] leading-[1px]">{opened()}</Text>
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
