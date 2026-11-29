// A stand-in for `OnboardingSession`. It never ships and it never calls `jira`. A `Scenario` picks what it
// does, so that a headless test, the onboarding test app (from `host.params`) and `openRealApp` (the safe
// default for `Onboarding.open`) all drive it with made-up data and a fake token that is never stored.
// It records its calls in `calls` as text: the token appears there as its length, never as text.
// It does not import `host`: a test file can build it directly.

import type { ConnectResult, FormCheck, Problem, ProjectRow, ProjectsView, ReviewState, SaveResult, SiteView } from "jira";

import type { OnboardingControls } from "./controls";

/** What the stand-in does:
 * `connect` ok | unauthorized | notFound | stopped; `connectMs` and `firstConnectMs` delays;
 * `firstConnect` the answer of the first call only, when it differs;
 * `projects` a count; `names` short | long; `list` ok | none | fail | cut;
 * `review` new | replace | refused | test; `save` ok | fail; `saveMs` a delay. */
export interface Scenario {
  connect: string;
  connectMs: number;
  firstConnectMs: number;
  firstConnect: string;
  projects: number;
  names: string;
  list: string;
  review: string;
  save: string;
  saveMs: number;
}

/** The defaults: everything works at once. */
export const DEFAULT_SCENARIO: Scenario = {
  connect: "ok",
  connectMs: 0,
  firstConnectMs: -1,
  firstConnect: "",
  projects: 12,
  names: "short",
  list: "ok",
  review: "new",
  save: "ok",
  saveMs: 0,
};

/** A scenario from named values (`host.params` in the test app). A value of the wrong type is ignored. */
export function scenarioFrom(read: (name: string) => unknown, base: Scenario = DEFAULT_SCENARIO): Scenario {
  const out: Record<string, string | number> = { ...base };
  for (const [name, fallback] of Object.entries(base)) {
    const value = read(name);
    if (typeof value === typeof fallback) out[name] = value as string | number;
  }
  return out as unknown as Scenario;
}

function later<T>(ms: number, value: () => T): Promise<T> {
  return ms > 0 ? new Promise((resolve) => setTimeout(() => resolve(value()), ms)) : Promise.resolve(value());
}

function problem(code: Problem["code"], title: string, fix: string, setting?: string): Problem {
  return { code, title, fix, setting: setting ?? null, project: null };
}

const LONG =
  "A very long project name that keeps going and going so that the row has to wrap onto a second line in a narrow window";

/** The stand-in and its record. */
export function fakeControls(scenario: Scenario = DEFAULT_SCENARIO): OnboardingControls & { calls: () => string } {
  const calls: string[] = [];
  let held = false;
  let selected: string[] = [];
  let connects = 0;
  const all = Array.from({ length: scenario.projects }, (_, index) => {
    const key = `P${String(index).padStart(2, "0")}`;
    return { key, name: scenario.names === "long" && index % 3 === 0 ? `${LONG} ${index}` : `Project number ${index}` };
  });

  function site(input: string): SiteView {
    const trimmed = input.trim().toLowerCase();
    if (trimmed === "") return { ok: false, address: null, text: "Enter your Jira site, such as your-company.", notice: null };
    if (!/^[a-z0-9-]+(\.atlassian\.net)?$/.test(trimmed) && !trimmed.startsWith("https://"))
      return { ok: false, address: null, text: "Use letters, numbers and hyphens only.", notice: null };
    const address = trimmed.startsWith("https://") ? trimmed : `https://${trimmed.replace(".atlassian.net", "")}.atlassian.net`;
    return { ok: true, address, text: `proji will use ${address}`, notice: null };
  }

  function view(filter: string): ProjectsView {
    const needle = filter.trim().toLowerCase();
    const matching = all.filter((p) => needle === "" || p.key.toLowerCase().includes(needle) || p.name.toLowerCase().includes(needle));
    const rows: ProjectRow[] = matching.slice(0, 200).map((p) => ({ key: p.key, name: p.name, title: `${p.name} (${p.key})`, selected: selected.includes(p.key) }));
    return {
      stale: false,
      ok: true,
      problem: null,
      rows,
      summary: needle === "" ? `${all.length} projects.` : `${matching.length} of ${all.length} projects match.`,
      selectedText: selected.length === 0 ? "No project selected" : `${selected.length} selected`,
      selectedCount: selected.length,
      canContinue: selected.length > 0,
      empty: all.length === 0 ? "This account can see no projects. Ask a Jira admin to add you to a project, then start again." : rows.length === 0 ? "No project matches the filter." : null,
      blocked: selected.length === 0 ? "Select at least one project." : null,
    };
  }

  const file = (name: string, action: string, note: string) => ({ name, path: `/Users/someone/Library/Application Support/com.boluatx.proji/${name}`, action, note });

  return {
    calls: () => calls.join("|"),
    checkForm(siteText, email, tokenEntered): FormCheck {
      const view = site(siteText);
      const emailError = /^[^@\s:]+@[^@\s:]+$/.test(email.trim()) ? null : email.trim() === "" ? "Enter the email address of your Atlassian account." : "That does not look like an email address.";
      const tokenError = tokenEntered || held ? null : "Paste your API token.";
      const blocked = view.ok ? (emailError ?? tokenError) : view.text;
      return { ok: blocked === null, site: view, emailError, tokenError, blocked, confirm: blocked === null ? `Your email and token will be sent to ${view.address}, and to nowhere else.` : null };
    },
    tokenHeld: () => held,
    async connect(siteText, email, token): Promise<ConnectResult> {
      calls.push(`connect(${token ? `token:${token.length}` : "held"})`);
      if (token) held = true;
      const mine = connects++;
      const wait = mine === 0 && scenario.firstConnectMs >= 0 ? scenario.firstConnectMs : scenario.connectMs;
      return later(wait, (): ConnectResult => {
        switch (mine === 0 && scenario.firstConnect !== "" ? scenario.firstConnect : scenario.connect) {
          case "unauthorized":
            return { stale: false, ok: false, problem: problem("unauthorized", "Jira did not accept the email and token", "Check the email and the token. The token must come from “Create API token”, not “Create API token with scopes”: proji does not support those yet. A token also stops working when it expires.", "token"), welcome: null };
          case "notFound":
            return { stale: false, ok: false, problem: problem("siteNotFound", `No Jira Cloud site answered at ${site(siteText).address}`, "Check the site name.", "site"), welcome: null };
          case "stopped":
            throw new Error("onboarding stopped before it finished");
          default:
            return { stale: false, ok: true, problem: null, welcome: "Signed in as Ada Lovelace." };
        }
      });
    },
    async loadProjects(_site, _email, filter): Promise<ProjectsView> {
      calls.push("loadProjects");
      if (scenario.list === "fail") return { ...view(filter), ok: false, rows: [], problem: problem("unexpectedReply", "Jira gave an unexpected answer", "Try again.", "site") };
      if (scenario.list === "none") all.length = 0;
      const result = view(filter);
      return scenario.list === "cut" ? { ...result, summary: `${result.summary} The list was cut off after 2000 projects, so some are missing.` } : result;
    },
    projectsView: (filter) => view(filter),
    toggleProject(key, filter) {
      calls.push(`toggle(${key})`);
      selected = selected.includes(key) ? selected.filter((k) => k !== key) : [...selected, key];
      return view(filter);
    },
    async review(): Promise<ReviewState> {
      calls.push("review");
      const replace = scenario.review === "replace";
      if (scenario.review === "refused")
        return { ok: false, problem: problem("saveFailed", "config.toml cannot be replaced", "config.toml is a symbolic link. proji never writes through a link. Remove it yourself, then start again. Nothing was saved.", "config.toml"), files: [], needsConfirmation: false, confirmText: null, yesNeeded: null, notes: [], localTest: false };
      if (scenario.review === "test")
        return { ok: true, problem: null, files: [file("credentials.json", "not touched", "This is a test. proji does not read or write it."), file("config.toml", "not touched", "This is a test. proji does not read or write it.")], needsConfirmation: false, confirmText: null, yesNeeded: null, notes: ["This is a test: JIRA_API_BASE is set. proji will not read, create or write any file, and nothing will be saved."], localTest: true };
      return {
        ok: true,
        problem: null,
        files: [file("credentials.json", replace ? "replace" : "new", replace ? "Has your own content. It is replaced, and the old content is lost." : "A new file."), file("config.toml", replace ? "replace" : "new", replace ? "Has your own content. It is replaced, and the old content is lost." : "A new file.")],
        needsConfirmation: replace,
        confirmText: replace ? "Replace credentials.json and config.toml with the new settings? The old content is lost. proji shows which file it is, never what is in it." : null,
        yesNeeded: replace ? "Tick the box to replace the files, or go back." : null,
        notes: replace ? ["proji keeps token_command and start_date_field from your old config.toml.", "token_command comes before credentials.json, so proji will not use the new token until you remove token_command from config.toml."] : [],
        localTest: false,
      };
    },
    async save(_site, _email, confirmed): Promise<SaveResult> {
      calls.push(`save(confirmed:${confirmed})`);
      return later(scenario.saveMs, (): SaveResult => {
        if (scenario.save === "fail") return { ok: false, problem: problem("saveFailed", "credentials.json could not be saved", "Check the disk and the folder. Nothing was changed.", "credentials.json"), saved: false, localTest: false, title: "Nothing was saved", summary: "", files: [], notes: [] };
        held = false;
        const test = scenario.review === "test";
        return {
          ok: true,
          problem: null,
          saved: !test,
          localTest: test,
          title: test ? "Nothing was saved" : "You're ready",
          summary: test ? "This is a test: JIRA_API_BASE is set, so no file was read, created or written." : "proji saved your settings and your token, and will connect to https://acme.atlassian.net.",
          files: [file("credentials.json", test ? "not touched" : "saved", test ? "Not touched, because this is a test." : "Your token, as plain text, readable only by you."), file("config.toml", test ? "not touched" : "saved", test ? "Not touched, because this is a test." : "Your site, email and projects.")],
          notes: [],
        };
      });
    },
    close() {
      calls.push("close");
      held = false;
    },
  };
}
