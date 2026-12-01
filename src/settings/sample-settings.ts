// A stand-in for the Settings members of a `Session`, for tests, the screenshot app and `openRealApp`. It
// answers from made-up data, records every call (the token appears as its length, never as text), and
// never touches a file, a token, a database or the network. `disconnect` here only flips a flag.

import type {
  ChangeReview,
  DisconnectOutcome,
  DisconnectPlan,
  JiraChoices,
  RealRequest,
  RealView,
  Problem,
  SaveOutcome,
  SettingsChange,
  SettingsCopy,
  SettingsView,
  TokenCheck,
} from "jira";

import type { SettingsSession } from "./controls";

export const TOKEN_URL = "https://id.atlassian.com/manage-profile/security/api-tokens";
export const HELP_URL = "https://support.atlassian.com/atlassian-account/docs/manage-api-tokens-for-your-atlassian-account/";

export function sampleCopy(): SettingsCopy {
  return {
    title: "Settings",
    plainTextWarning: "proji stores the token as plain text in credentials.json, in a private folder on this Mac that only you can open.",
    expiryNote: "A token expires after one year by default. Create it with “Create API token”, not “Create API token with scopes”.",
    rewriteNote: "Saving writes config.toml again. Its comments and its layout are not kept.",
    identityNote: "The site and the email cannot be changed here. To connect another site or account, disconnect first.",
    tokenLinks: [
      { label: "Create a token", url: TOKEN_URL },
      { label: "Atlassian's help", url: HELP_URL },
    ],
    revokeNote: "proji cannot revoke a token. It keeps working at Atlassian until you revoke it there.",
    revokeLink: { label: "Revoke a token", url: TOKEN_URL },
    offlineNote: "This view works from the saved settings and the saved issues. It makes no request until you press a check.",
  };
}

/** What Rust answers about changes on this site (`settings/real.rs`), with two made-up projects. Allowing turns it on for the made-up
 * project that was reviewed. */
export function sampleReal(request: RealRequest, on = request.step === "allow"): RealView {
  const review = request.step === "review" ? { lines: [`Site: https://acme.atlassian.net`, `Project: ${request.project}`, ...request.actions.map((word) => `Allowed: ${word}`)], fingerprint: `seen-${request.project}-${request.actions.join("+")}` } : null;
  return {
    canAllow: true,
    on,
    text: on ? "On for project APP." : "Off. proji changes nothing on this Jira site.",
    lines: on ? ["Site: https://acme.atlassian.net", "Project: APP, App Platform"] : [],
    allowedProject: on ? "10" : null,
    allowedActions: on ? ["comment"] : [],
    projects: [
      { id: "10", text: "APP, App Platform" },
      { id: "11", text: "OPS, Operations" },
    ],
    actions: [
      { word: "status", text: "Change the status" },
      { word: "comment", text: "Add a comment" },
    ],
    review,
    problem: null,
  };
}

export function sampleSettings(over: Partial<SettingsView> = {}): SettingsView {
  return {
    problem: null,
    localTest: false,
    site: "https://acme.atlassian.net",
    email: "ada@example.com",
    account: "Ada Lovelace",
    tokenSource: "The file credentials.json, as plain text that only you can read.",
    tokenBlocked: null,
    projects: ["APP", "OPS"],
    startField: null,
    closedDays: 90,
    closedChoices: [30, 60, 90, 180, 365],
    closedMin: 7,
    closedMax: 365,
    closedDefault: 90,
    configPath: "/Users/made-up/Library/Application Support/proji/config.toml",
    credentialsPath: "/Users/made-up/Library/Application Support/proji/credentials.json",
    dataPath: "/Users/made-up/Library/Application Support/proji/data",
    blocked: null,
    disconnectBlocked: null,
    ...over,
  };
}

export function sampleChoicesList(): JiraChoices {
  return {
    stale: false,
    ok: true,
    problem: null,
    projects: [
      { key: "APP", title: "App (APP)" },
      { key: "OPS", title: "Operations (OPS)" },
      { key: "WEB", title: "Web (WEB)" },
    ],
    fields: [
      { id: "customfield_10015", title: "Start date (customfield_10015)" },
      { id: "customfield_10016", title: "Start date (customfield_10016)" },
    ],
    note: "3 projects and 2 date fields.",
  };
}

export function samplePlan(over: Partial<DisconnectPlan> = {}): DisconnectPlan {
  const dir = "/Users/made-up/Library/Application Support/proji";
  return {
    blocked: null,
    warnings: [],
    fingerprint: "fp-none",
    removes: [
      { what: "The saved token (credentials.json)", path: `${dir}/credentials.json` },
      { what: "The settings (config.toml)", path: `${dir}/config.toml` },
      { what: "The saved issues of this site", path: `${dir}/data/jira-acme-0123.sqlite` },
    ],
    stays: [
      { what: "The saved issues of other sites and accounts.", path: null },
      { what: "The token at Atlassian. It keeps working until you revoke it there.", path: null },
    ],
    ...over,
  };
}

const problem = (title: string, fix: string, code: Problem["code"] = "saveFailed", setting: string | null = null): Problem => ({ code, title, fix, setting, project: null });

/** What the stand-in does. Each member of `answers` replaces one answer; a function may return a promise that a test holds. */
export interface SettingsScript {
  view?: () => SettingsView | Promise<SettingsView>;
  choices?: () => JiraChoices | Promise<JiraChoices>;
  review?: (change: SettingsChange) => ChangeReview | Promise<ChangeReview>;
  save?: (reviewId: number) => SaveOutcome | Promise<SaveOutcome>;
  checkToken?: (length: number) => TokenCheck | Promise<TokenCheck>;
  saveToken?: (confirmed: boolean) => SaveOutcome | Promise<SaveOutcome>;
  plan?: () => DisconnectPlan | Promise<DisconnectPlan>;
  real?: (request: RealRequest) => RealView | Promise<RealView>;
  disconnect?: (shown: string) => DisconnectOutcome | Promise<DisconnectOutcome>;
}

export function sampleReview(over: Partial<ChangeReview> = {}): ChangeReview {
  return {
    stale: false,
    ok: true,
    problem: null,
    changed: true,
    lines: ["Closed issues are kept for 30 days, not 90.", "The next sync is a full one. A sync that fails or does not finish removes nothing."],
    fullSync: true,
    removal: "Closed issues that became done more than 30 days ago can go. How many depends on Jira, so no number is shown.",
    rewrite: "Saving writes config.toml again. Its comments and its layout are not kept.",
    reviewId: 1,
    ...over,
  };
}

const saved = (text: string): SaveOutcome => ({ stale: false, ok: true, problem: null, text });

/** The stand-in and what a test can do with it. */
export function createSettingsStandIn(script: SettingsScript = {}) {
  const calls: string[] = [];
  let current = sampleSettings();
  let connected = true;
  const session: SettingsSession = {
    settingsCopy: () => sampleCopy(),
    readSettings() {
      calls.push("readSettings");
      return Promise.resolve(script.view === undefined ? current : script.view());
    },
    loadSettingsChoices() {
      calls.push("loadSettingsChoices");
      return Promise.resolve(script.choices === undefined ? sampleChoicesList() : script.choices());
    },
    checkSettings(change) {
      calls.push(`checkSettings ${JSON.stringify(change)}`);
      return Promise.resolve(script.review === undefined ? sampleReview() : script.review(change));
    },
    saveSettings(reviewId) {
      calls.push(`saveSettings ${reviewId}`);
      return Promise.resolve(script.save === undefined ? saved("Saved. The next sync is a full one.") : script.save(reviewId));
    },
    checkToken(token) {
      calls.push(`checkToken length ${token.length}`);
      return Promise.resolve(script.checkToken === undefined ? { stale: false, ok: true, problem: null, text: "Jira accepted the token for Ada Lovelace. It is not saved yet." } : script.checkToken(token.length));
    },
    saveToken(confirmed) {
      calls.push(`saveToken ${confirmed}`);
      return Promise.resolve(script.saveToken === undefined ? saved("The new token is saved. proji uses it for the next request.") : script.saveToken(confirmed));
    },
    forgetSettings() {
      calls.push("forgetSettings");
    },
    realChanges(request) {
      calls.push(`realChanges ${request.step} ${request.project ?? "-"} ${request.actions.join(",")} ${request.fingerprint ?? "-"}`);
      return Promise.resolve(script.real === undefined ? sampleReal(request) : script.real(request));
    },
    disconnectPlan() {
      calls.push("disconnectPlan");
      return Promise.resolve(script.plan === undefined ? samplePlan() : script.plan());
    },
    disconnect(shown) {
      calls.push(`disconnect ${shown}`);
      if (script.disconnect !== undefined) return Promise.resolve(script.disconnect(shown));
      connected = false;
      return Promise.resolve({
        done: true,
        problem: null,
        removed: samplePlan().removes,
        left: [],
        text: "The connection is removed. The token still works at Atlassian until you revoke it there.",
        notes: [],
        plan: null,
      });
    },
  };
  return {
    session,
    calls,
    /** Changes what `readSettings` answers. */
    set(next: SettingsView) {
      current = next;
    },
    connected: () => connected,
  };
}

export const failed = (title: string, fix: string, setting: string | null = null): SaveOutcome => ({
  stale: false,
  ok: false,
  problem: problem(title, fix, "saveFailed", setting),
  text: "Nothing was saved.",
});
