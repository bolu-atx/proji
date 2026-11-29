// The state of onboarding: which step, what was typed, and the last answers of Rust. It orders the
// calls and drops old answers. It decides nothing about the data: every check, every text and every
// link is Rust's (`Onboarding`, `OnboardingSession` in ext/jira/src/onboarding/).
//
// The token: it lives in `token` only while it is typed. `connect()` hands it to Rust once and
// clears the signal at once. Rust keeps it and never sends it back, so a second try after an error
// needs no retyping: the field then says that a token is held.

import { cleanup, computed, signal } from "nsh";
import type { OnboardingCopy, ProjectsView, ReviewState, SaveResult } from "jira";

import type { OnboardingControls } from "./controls";

/** The screens, in order. */
export type Step = "connect" | "confirm" | "projects" | "review" | "done";

/** The steps that a person counts. */
export const STEPS: readonly Step[] = ["connect", "confirm", "projects", "review", "done"];

/** What is running now. */
export type Busy = "signin" | "projects" | "review" | "saving";

/** A problem to show: Rust's `Problem`, or the text of a call that did not finish. */
export interface Notice {
  title: string;
  fix: string;
  setting?: string | null;
}

/** The fields that a problem can be about. */
export type Field = "site" | "email" | "token";

/** Everything that the onboarding screens need, made by [`createOnboarding`]. */
export function createOnboarding(options: {
  controls: OnboardingControls;
  copy: OnboardingCopy;
  /** The person pressed the last button, after the save. The app starts the first sync here. */
  onDone: (result: SaveResult) => void;
  /** The person cancelled. With no function here, there is no "Not now" button and Esc does nothing
   * on the first screen. */
  onCancel?: () => void;
  /** Opens a link. It is called only with an address from `copy.links`. */
  openLink: (url: string) => Promise<unknown>;
  /** The site and email to start with (`Onboarding.status()` gives them when only the token is
   * missing). */
  initial?: { site?: string | null; email?: string | null };
}) {
  const { controls, copy } = options;
  const step = signal<Step>("connect");
  const site = signal(options.initial?.site ?? "");
  const email = signal(options.initial?.email ?? "");
  const token = signal("");
  const filter = signal("");
  /** True once the person pressed Continue with a form that was not ok: errors show then. */
  const submitted = signal(false);
  const busy = signal<Busy | null>(null);
  const problem = signal<Notice | null>(null);
  const welcome = signal<string | null>(null);
  const view = signal<ProjectsView | null>(null);
  const review = signal<ReviewState | null>(null);
  const confirmed = signal(false);
  const saved = signal<SaveResult | null>(null);
  const linkFailed = signal(false);
  /** Mirrors `controls.tokenHeld()`: updated after each call that can change it. */
  const held = signal(false);

  let attempt = 0; // a call that ends when this has moved on is old: its answer is dropped
  let closed = false;
  cleanup(() => {
    closed = true;
    token.set("");
    controls.close();
  });

  const form = computed(() => {
    void held();
    return controls.checkForm(site(), email(), token().length > 0);
  });

  /** The field that the current problem is about, for the focus and the inline error. */
  const problemField = computed((): Field | null => {
    const setting = problem()?.setting;
    return setting === "site" || setting === "email" || setting === "token" ? setting : null;
  });

  const stopped = (error: unknown): Notice => ({
    title: "Something went wrong",
    fix: error instanceof Error && error.message ? error.message : "The call did not finish. Try again.",
  });

  function fresh(mine: number): boolean {
    return !closed && mine === attempt;
  }

  async function connect() {
    if (busy() !== null || closed) return; // a double click does nothing
    const mine = ++attempt;
    const typed = token();
    token.set(""); // handed over once, now
    problem.set(null);
    busy.set("signin");
    try {
      const result = await controls.connect(site(), email(), typed.length > 0 ? typed : null);
      if (!fresh(mine) || result.stale) return;
      held.set(controls.tokenHeld());
      if (!result.ok) {
        problem.set(result.problem ?? stopped(null));
        step.set("connect");
        busy.set(null);
        return;
      }
      welcome.set(result.welcome ?? null);
      busy.set("projects");
      const list = await controls.loadProjects(site(), email(), filter());
      if (!fresh(mine) || list.stale) return;
      busy.set(null);
      if (!list.ok) {
        problem.set(list.problem ?? stopped(null));
        step.set("connect");
        return;
      }
      view.set(list);
      step.set("projects");
    } catch (error) {
      if (!fresh(mine)) return;
      held.set(controls.tokenHeld());
      problem.set(stopped(error));
      step.set("connect");
      busy.set(null);
    }
  }

  async function goReview() {
    if (busy() !== null || closed) return;
    const mine = ++attempt;
    problem.set(null);
    busy.set("review");
    try {
      const result = await controls.review(site(), email());
      if (!fresh(mine)) return;
      busy.set(null);
      if (!result.ok) {
        problem.set(result.problem ?? stopped(null));
        return;
      }
      review.set(result);
      confirmed.set(false);
      step.set("review");
    } catch (error) {
      if (!fresh(mine)) return;
      busy.set(null);
      problem.set(stopped(error));
    }
  }

  async function save() {
    if (busy() !== null || closed) return;
    const asked = review();
    if (asked === null || (asked.needsConfirmation && !confirmed())) return;
    const mine = ++attempt;
    problem.set(null);
    busy.set("saving");
    try {
      const result = await controls.save(site(), email(), confirmed());
      if (!fresh(mine)) return;
      busy.set(null);
      held.set(controls.tokenHeld());
      if (!result.ok) {
        problem.set(result.problem ?? stopped(null));
        return;
      }
      saved.set(result);
      step.set("done");
    } catch (error) {
      if (!fresh(mine)) return;
      busy.set(null);
      problem.set(stopped(error));
    }
  }

  /** Return, or the main button: the next step. */
  function next() {
    if (busy() !== null || closed) return;
    switch (step()) {
      case "connect":
        if (!form().ok) {
          submitted.set(true);
          return;
        }
        submitted.set(false);
        problem.set(null);
        step.set("confirm");
        return;
      case "confirm":
        void connect();
        return;
      case "projects":
        if (view()?.canContinue) void goReview();
        return;
      case "review":
        void save();
        return;
      case "done":
        finish();
        return;
    }
  }

  /** Esc, or the Back button. What was typed stays. While something runs, the answer is dropped. */
  function back() {
    // A save that was agreed to cannot be stopped halfway: wait for its result.
    if (closed || step() === "done" || busy() === "saving") return;
    if (busy() !== null) {
      attempt++;
      busy.set(null);
      held.set(controls.tokenHeld()); // Rust may hold the token that was just handed over
      return;
    }
    problem.set(null);
    switch (step()) {
      case "connect":
        cancel();
        return;
      case "confirm":
        step.set("connect");
        return;
      case "projects":
        step.set("connect");
        return;
      case "review":
        step.set("projects");
        return;
    }
  }

  /** Whether Back does anything now. */
  function canGoBack(): boolean {
    if (closed || step() === "done" || busy() === "saving") return false;
    return step() !== "connect" || busy() !== null || options.onCancel !== undefined;
  }

  /** "Not now": forgets the token, changes no file, and tells the app. */
  function cancel() {
    if (closed || saved() !== null || options.onCancel === undefined) return;
    attempt++;
    closed = true;
    token.set("");
    controls.close();
    busy.set(null);
    options.onCancel();
  }

  /** The last button: the app starts the first sync. */
  function finish() {
    const result = saved();
    if (closed || result === null) return;
    closed = true;
    controls.close();
    options.onDone(result);
  }

  function toggleProject(key: string) {
    if (busy() !== null || closed) return;
    view.set(controls.toggleProject(key, filter()));
  }

  function setFilter(text: string) {
    filter.set(text);
    if (view() !== null) view.set(controls.projectsView(text));
  }

  async function openLink(url: string) {
    // Only the exact addresses of Rust's links.
    if (!copy.links.some((link) => link.url === url)) return;
    linkFailed.set(false);
    try {
      const result = (await options.openLink(url)) as { opened?: boolean } | undefined;
      if (result && result.opened === false) linkFailed.set(true);
    } catch {
      linkFailed.set(true);
    }
  }

  return {
    copy,
    step,
    site,
    email,
    token,
    filter,
    submitted,
    busy,
    problem,
    problemField,
    welcome,
    view,
    review,
    confirmed,
    saved,
    held,
    linkFailed,
    form,
    next,
    back,
    canGoBack,
    cancel,
    finish,
    connect,
    toggleProject,
    setFilter,
    openLink,
    setSite: (text: string) => site.set(text),
    setEmail: (text: string) => email.set(text),
    setToken: (text: string) => token.set(text),
    setConfirmed: (yes: boolean) => confirmed.set(yes),
    hasCancel: options.onCancel !== undefined,
  };
}

/** What the screens and the actions need. */
export type Onboarding = ReturnType<typeof createOnboarding>;
