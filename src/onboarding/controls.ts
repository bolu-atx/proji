// What the onboarding screen needs from Rust. `OnboardingSession` (from "jira") has all of it.
// The tests and the test apps give stand-ins with the same members, so that no test needs the
// real Rust code, and the end-to-end app (tests/e2e) gives the real one.

import type { ConnectResult, FormCheck, ProjectsView, ReviewState, SaveResult } from "jira";

/** The members of `OnboardingSession` that the screen calls. Every check and every text is Rust's. */
export interface OnboardingControls {
  /** Checks the first screen. Nothing is sent. */
  checkForm(site: string, email: string, tokenEntered: boolean): FormCheck;
  /** True if Rust holds a token. Then the token field may stay empty. */
  tokenHeld(): boolean;
  /** Signs in. `token` is passed in once, or left out to use the held one. */
  connect(site: string, email: string, token?: string | null): Promise<ConnectResult>;
  /** Reads the project list. */
  loadProjects(site: string, email: string, filter: string): Promise<ProjectsView>;
  /** The list with `filter` applied. */
  projectsView(filter: string): ProjectsView;
  /** Selects or deselects one project. */
  toggleProject(key: string, filter: string): ProjectsView;
  /** Shows what will be written. */
  review(site: string, email: string): Promise<ReviewState>;
  /** Writes the files. */
  save(site: string, email: string, confirmed: boolean): Promise<SaveResult>;
  /** Forgets the token and stops the requests. */
  close(): void;
}
