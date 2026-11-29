// Made-up results of `Setup.check()`, for tests and for the screenshot app. They are stand-ins: the
// real texts come from Rust (`ext/jira/src/problem.rs` and `check.rs`), and the end-to-end tests in
// tests/e2e check those. No real site, email or token is here.

import type { Problem, ProjectReport, Report } from "jira";

export const ACCOUNT_ID = "stand-in-account-0001"; // a test checks that this never shows

const SITE = "example.test";
const EMAIL = "someone@example.test";

function project(key: string, name: string | null, state: ProjectReport["state"], problem: Problem | null = null): ProjectReport {
  return {
    key,
    title: name === null ? key : `${name} (${key})`,
    status: state === "passed" ? "Passed" : state === "failed" ? "Problem" : "Not checked",
    id: name === null ? null : `100${key.length}`,
    name,
    state,
    problem,
  };
}

const DETAILS = [
  { label: "Site", value: SITE },
  { label: "Email", value: EMAIL },
  { label: "Token from", value: "the JIRA_API_TOKEN setting" },
];

/** A good setup: two projects. */
export function goodReport(): Report {
  return {
    ok: true,
    summary: `Connected to ${SITE} as Test Person. 2 projects checked.`,
    site: SITE,
    email: EMAIL,
    tokenSource: "env",
    details: DETAILS,
    account: { accountId: ACCOUNT_ID, displayName: "Test Person" },
    projects: [project("APP", "App Platform", "passed"), project("OPS", "Operations", "passed")],
    startField: {
      id: "customfield_10015",
      title: "Start date field: Start date (customfield_10015)",
      status: "Passed",
      name: "Start date",
      state: "passed",
      problem: null,
    },
    problems: [],
  };
}

export const MISSING_PROJECT: Problem = {
  code: "projectNotFound",
  title: "Project not found",
  fix: "Check the key NOPE in `projects`, and that this account can see the project.",
  setting: "projects",
  project: "NOPE",
};

/** One bad project among good ones. */
export function badProjectReport(): Report {
  return {
    ...goodReport(),
    ok: false,
    summary: "1 problem found.",
    projects: [project("APP", "App Platform", "passed"), project("NOPE", null, "failed", MISSING_PROJECT), project("OPS", "Operations", "passed")],
    problems: [MISSING_PROJECT],
  };
}

const LONG = "a-very-long-setting-name-that-has-no-break-and-keeps-going-until-the-pane-is-full-of-it";

/** Several problems at once, with long text. */
export function manyProblemsReport(): Report {
  const problems: Problem[] = [
    {
      code: "unauthorized",
      title: "Jira did not accept the token, so none of the projects could be checked until it works",
      fix: "Create a new API token, put it in JIRA_API_TOKEN, and check again. If your site uses single sign-on, make sure that the token belongs to the account in the `email` setting.",
      setting: "JIRA_API_TOKEN",
      project: null,
    },
    { ...MISSING_PROJECT, project: "A-VERY-LONG-PROJECT-KEY-THAT-STILL-HAS-TO-WRAP-INSIDE-THE-PANE" },
    {
      code: "startFieldWrongType",
      title: "The start date field does not hold a date",
      fix: `Set \`start_date_field\` to the ID of a date field, such as customfield_10015. ${LONG}`,
      setting: "start_date_field",
      project: null,
    },
  ];
  return {
    ...goodReport(),
    ok: false,
    summary: "3 problems found.",
    projects: [project("APP", "App Platform", "notChecked"), project("NOPE", null, "failed", problems[1]!)],
    startField: {
      id: "customfield_10099",
      title: "Start date field: customfield_10099",
      status: "Problem",
      name: null,
      state: "failed",
      problem: problems[2]!,
    },
    problems,
  };
}

/** No config file: nothing else could be checked. */
export function noConfigReport(): Report {
  const problem: Problem = {
    code: "configMissing",
    title: "No config file",
    fix: "Create /tmp/example/config.toml with the settings site, email and projects.",
    setting: null,
    project: null,
  };
  return {
    ok: false,
    summary: "Setup is not complete. No config file",
    site: null,
    email: null,
    tokenSource: null,
    details: [],
    account: null,
    projects: [],
    startField: null,
    problems: [problem],
  };
}
