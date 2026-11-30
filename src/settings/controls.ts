// What the Settings view needs from Rust: the members of the `Session` that Settings uses (story 6.3). They
// are members of the session, not of a module, so a test that replaces `Library.open` replaces all of
// them, and none can reach a real file, token or Jira site by accident. Every check, rule, file
// operation and sentence is Rust's (ext/jira/src/settings/). TSX draws and passes input.

import type {
  ChangeReview,
  DisconnectOutcome,
  DisconnectPlan,
  JiraChoices,
  RealRequest,
  RealView,
  SaveOutcome,
  SettingsChange,
  SettingsCopy,
  SettingsView,
  TokenCheck,
} from "jira";

/** The members of `Session` that Settings calls. */
export interface SettingsSession {
  /** The fixed texts. */
  settingsCopy(): SettingsCopy;
  /** What is set now. It makes no request and runs no command. */
  readSettings(): Promise<SettingsView>;
  /** The projects and date fields of the site (a request, only on a press). */
  loadSettingsChoices(): Promise<JiraChoices>;
  /** Checks a change with Jira and says what it will change. It writes nothing. */
  checkSettings(change: SettingsChange): Promise<ChangeReview>;
  /** Writes the settings that `checkSettings` accepted. */
  saveSettings(reviewId: number): Promise<SaveOutcome>;
  /** Checks a typed token. It is passed in once, and Rust holds it. */
  checkToken(token: string): Promise<TokenCheck>;
  /** Saves the token that `checkToken` accepted. `confirmed` is the yes to plain text. */
  saveToken(confirmed: boolean): Promise<SaveOutcome>;
  /** Forgets a checked token and a reviewed change, and stops the request that runs. */
  forgetSettings(): void;
  /** The permission for changes on this Jira site (story 8.6): look, review a choice, allow what was reviewed, or turn it off. Files only. */
  realChanges(request: RealRequest): Promise<RealView>;
  /** What Disconnect would remove and what stays. It changes nothing. */
  disconnectPlan(): Promise<DisconnectPlan>;
  /** Disconnects. `shown` is the person's yes: the `fingerprint` of the plan that the panel shows. If Rust finds other
   * warnings, nothing is removed and the answer carries the new plan. */
  disconnect(shown: string): Promise<DisconnectOutcome>;
}
