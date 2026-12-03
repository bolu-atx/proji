// The state of the Settings view (story 6.3). It orders the calls, drops old answers, keeps what was typed and
// decides nothing about the data: every check, every rule, every file operation and every sentence is Rust's
// (`Session` members in ext/jira/src/library.rs, see `controls.ts`).
//
// The token: it lives in `token` only while it is typed. `checkToken()` hands it to Rust once and clears the
// signal at once, also when the call fails and when the view closes. Rust holds a checked token and never
// sends it back.
//
// Old answers: every call takes a number first. An answer that comes after a newer call of the same kind, after
// an edit that makes it out of date, or after the view closed changes nothing.
//
// Settings starts nothing by itself: it reads the saved settings when it opens, and every request to Jira
// (the lists, the check, the token check) starts only from a press or an action.

import { cleanup, computed, signal, untracked } from "nsh";
import type { ChangeReview, DisconnectOutcome, DisconnectPlan, JiraChoices, SettingsCopy, SettingsView, TokenCheck } from "jira";

import type { SettingsSession } from "./controls";
import { createRealChanges } from "./real-state";

/** What runs now. At most one thing at a time, so that a double press does nothing. */
export type Busy = "loading" | "choices" | "check" | "save" | "tokenCheck" | "tokenSave" | "plan" | "disconnect";

/** A message to show: Rust's problem, or the text of a call that did not finish. */
export interface Notice {
  title: string;
  fix: string;
}

/** Where the focus goes when Settings opens for one setting. */
export type Place = "projects" | "closed" | "token";

/** The tabs, in their order. Each holds one kind of setting. */
export const TABS = [
  { id: "account", title: "Account" },
  { id: "sync", title: "Sync" },
  { id: "changes", title: "Jira changes" },
  { id: "shortcuts", title: "Shortcuts" },
  { id: "files", title: "Files" },
] as const;
export type Tab = (typeof TABS)[number]["id"];

const TAB_OF: Record<Place, Tab> = { projects: "sync", closed: "sync", token: "account" };

/** The days as a number for Rust. Text that is not a whole number gives 0, which Rust refuses with its own sentence. */
const toDays = (text: string): number => (/^\d{1,6}$/.test(text.trim()) ? Number(text.trim()) : 0);

const stopped = (error: unknown): Notice => ({
  title: "Something went wrong",
  fix: error instanceof Error && error.message ? error.message : "The call did not finish. Try again.",
});

/** Everything that the Settings view needs. Call it in a component: the held token is forgotten with it. */
export function createSettings(options: {
  session: () => SettingsSession | null;
  /** Opens a link. It is called only with an address from `copy`. */
  openLink: (url: string) => Promise<unknown>;
  /** The connection was removed. The app shows onboarding. */
  onDisconnected: () => void;
  /** What is allowed on a real site may have changed. */
  onRealChanged?: () => void;
}) {
  const open = signal(false);
  const copy = signal<SettingsCopy | null>(null);
  const view = signal<SettingsView | null>(null);
  const busy = signal<Busy | null>(null);
  const place = signal<Place | null>(null);
  const tab = signal<Tab>("account");
  // What the person edits. Set from `view` when it is read.
  const projects = signal<string[]>([]);
  const field = signal("");
  const days = signal("90");
  const choices = signal<JiraChoices | null>(null);
  const review = signal<ChangeReview | null>(null);
  const problem = signal<Notice | null>(null);
  const message = signal<string | null>(null);
  // The token.
  const token = signal("");
  const tokenResult = signal<TokenCheck | null>(null);
  const plainOk = signal(false);
  // Panels that ask before something happens.
  const discarding = signal<(() => void) | null>(null);
  const plan = signal<DisconnectPlan | null>(null);
  const outcome = signal<DisconnectOutcome | null>(null);
  const linkFailed = signal(false);

  let serial = 0; // a call that ends when this has moved on is old
  let edits = 0; // an answer that was asked for before the last edit is old too
  let busyOf = 0; // the call that set `busy`
  let closed = false;
  const mine = () => ++serial;
  const fresh = (number: number) => !closed && open() && number === serial;
  /** Starts a call: a new number, and `busy`. */
  function begin(kind: Busy): number {
    const number = mine();
    busyOf = number;
    busy.set(kind);
    return number;
  }
  /** Ends a call. Only the call that set `busy` clears it. */
  function end(number: number) {
    if (!closed && busyOf === number) busy.set(null);
  }

  const current = () => options.session();
  const real = createRealChanges({ session: current, changed: () => options.onRealChanged?.() });

  /** The edits differ from what is saved, or a token is typed or checked. */
  const dirty = computed(() => {
    const saved = view();
    if (token().length > 0 || tokenResult()?.ok === true) return true;
    if (saved === null) return false;
    const now = projects();
    return now.length !== saved.projects.length || now.some((key, index) => key !== saved.projects[index]) || field() !== (saved.startField ?? "") || days().trim() !== String(saved.closedDays);
  });

  function forget() {
    token.set("");
    tokenResult.set(null);
    plainOk.set(false);
    current()?.forgetSettings();
  }

  function resetEdits(read: SettingsView) {
    projects.set([...read.projects]);
    field.set(read.startField ?? "");
    days.set(String(read.closedDays));
    review.set(null);
    choices.set(null);
  }

  async function read(number: number) {
    const session = current();
    if (session === null) return;
    busy.set("loading");
    busyOf = number;
    try {
      copy.set(session.settingsCopy());
      const answer = await session.readSettings();
      if (!fresh(number)) return;
      view.set(answer);
      resetEdits(answer);
      problem.set(answer.problem == null ? null : { title: answer.problem.title, fix: answer.problem.fix });
    } catch (error) {
      if (fresh(number)) problem.set(stopped(error));
    } finally {
      end(number);
    }
  }

  /** While Disconnect runs, its panel stays on screen. */
  const canSwitch = () => busy() !== "disconnect";

  /** Shows a tab, and puts the focus on one of its settings if `at` says so. What is edited stays, also a typed token. A
   * question that waits for a yes (the Disconnect panel, the form of the changes) closes: a yes is only for what shows. */
  function go(next: Tab, at: Place | null = null) {
    if (!untracked(canSwitch)) return;
    place.set(at);
    if (untracked(tab) === next) return;
    plan.set(null);
    real.cancel();
    tab.set(next);
  }

  /** Opens the view. `at` puts the focus on one setting (the timeline's notice does). It reads files only. */
  function show(at: Place | null = null) {
    if (open()) {
      if (at === null) place.set(null);
      else go(TAB_OF[at], at);
      return;
    }
    closed = false;
    outcome.set(null);
    plan.set(null);
    message.set(null);
    problem.set(null);
    discarding.set(null);
    place.set(at);
    tab.set(at === null ? "account" : TAB_OF[at]);
    open.set(true);
    void read(mine());
    real.load();
  }

  /** Closes the view and forgets everything that is held: the typed token, a checked token, a review. */
  function close() {
    serial++;
    forget();
    real.reset();
    open.set(false);
    view.set(null);
    choices.set(null);
    review.set(null);
    plan.set(null);
    discarding.set(null);
    busy.set(null);
  }

  /** Leaves Settings to do `next`. With unsaved changes it asks first. */
  function leave(next: () => void) {
    if (!untracked(open)) {
      next();
      return;
    }
    if (untracked(dirty)) {
      discarding.set(() => {
        close();
        next();
      });
      return;
    }
    close();
    next();
  }

  /** "Back": closes a panel that is open, else leaves for the Issues view (`next` is given by the app). */
  function back(next: () => void) {
    if (untracked(plan) !== null && untracked(busy) !== "disconnect") {
      plan.set(null);
      return;
    }
    if (untracked(discarding) !== null) {
      discarding.set(null);
      return;
    }
    if (untracked(real.editing) && real.cancel()) return;
    leave(next);
  }

  function discard() {
    const run = untracked(discarding);
    discarding.set(null);
    run?.();
  }

  // Edits make an old check out of date.
  const edited = () => {
    edits++;
    review.set(null);
    message.set(null);
    problem.set(null);
  };
  const setField = (id: string) => {
    edited();
    field.set(id);
  };
  const setDays = (text: string) => {
    edited();
    days.set(text);
  };
  const toggleProject = (key: string) => {
    edited();
    const now = projects();
    projects.set(now.includes(key) ? now.filter((each) => each !== key) : [...now, key]);
  };

  const canEdit = () => view() !== null && view()?.blocked == null && view()?.problem == null && busy() === null;

  async function loadChoices() {
    if (!canEdit()) return;
    const session = current();
    if (session === null) return;
    go("sync");
    const number = begin("choices");
    problem.set(null);
    const seen = edits;
    try {
      const answer = await session.loadSettingsChoices();
      if (!fresh(number) || answer.stale || seen !== edits) return;
      if (!answer.ok) problem.set(answer.problem == null ? null : { title: answer.problem.title, fix: answer.problem.fix });
      else choices.set(answer);
    } catch (error) {
      if (fresh(number)) problem.set(stopped(error));
    } finally {
      end(number);
    }
  }

  async function check() {
    if (!canEdit()) return;
    const session = current();
    if (session === null) return;
    go("sync");
    const number = begin("check");
    problem.set(null);
    message.set(null);
    review.set(null);
    const seen = edits;
    try {
      const answer = await session.checkSettings({ projects: projects(), startField: field().trim() === "" ? null : field().trim(), closedDays: toDays(days()) });
      if (!fresh(number) || answer.stale || seen !== edits) return;
      if (answer.ok) review.set(answer);
      else problem.set(answer.problem == null ? null : { title: answer.problem.title, fix: answer.problem.fix });
    } catch (error) {
      if (fresh(number)) problem.set(stopped(error));
    } finally {
      end(number);
    }
  }

  const canSave = () => {
    const now = review();
    return tab() === "sync" && now !== null && now.ok && now.changed && busy() === null && view()?.blocked == null;
  };

  async function save() {
    const now = untracked(review);
    if (!canSave() || now === null) return;
    const session = current();
    if (session === null) return;
    const number = begin("save");
    try {
      const answer = await session.saveSettings(now.reviewId);
      if (!fresh(number) || answer.stale) return;
      if (!answer.ok) {
        problem.set(answer.problem == null ? { title: "The settings were not saved", fix: answer.text } : { title: answer.problem.title, fix: answer.problem.fix });
        review.set(null);
        return;
      }
      message.set(answer.text);
      problem.set(null);
      review.set(null);
      const again = await session.readSettings();
      if (!fresh(number)) return;
      view.set(again);
      resetEdits(again);
    } catch (error) {
      if (fresh(number)) problem.set(stopped(error));
    } finally {
      end(number);
    }
  }

  const tokenBlocked = (): string | null => view()?.tokenBlocked ?? null;
  const canCheckToken = () => token().length > 0 && view() !== null && tokenBlocked() === null && view()?.blocked == null && busy() === null;

  async function checkToken() {
    if (!canCheckToken()) return;
    const session = current();
    if (session === null) return;
    go("account");
    const number = begin("tokenCheck");
    const typed = token();
    token.set(""); // handed over once, now. It is cleared when the call fails, too.
    tokenResult.set(null);
    plainOk.set(false);
    problem.set(null);
    message.set(null);
    try {
      const answer = await session.checkToken(typed);
      if (!fresh(number) || answer.stale) return;
      if (answer.ok) tokenResult.set(answer);
      else problem.set(answer.problem == null ? { title: "The token was not accepted", fix: answer.text } : { title: answer.problem.title, fix: answer.problem.fix });
    } catch (error) {
      if (fresh(number)) problem.set(stopped(error));
    } finally {
      end(number);
    }
  }

  const canSaveToken = () => tab() === "account" && tokenResult()?.ok === true && plainOk() && busy() === null;

  async function saveToken() {
    if (!canSaveToken()) return;
    const session = current();
    if (session === null) return;
    const number = begin("tokenSave");
    try {
      const answer = await session.saveToken(plainOk());
      if (!fresh(number) || answer.stale) return;
      tokenResult.set(null);
      plainOk.set(false);
      if (answer.ok) {
        message.set(answer.text);
        problem.set(null);
      } else {
        problem.set(answer.problem == null ? { title: "The token was not saved", fix: answer.text } : { title: answer.problem.title, fix: answer.problem.fix });
      }
    } catch (error) {
      if (fresh(number)) {
        tokenResult.set(null);
        problem.set(stopped(error));
      }
    } finally {
      end(number);
    }
  }

  /** Shows what Disconnect would remove and what stays. It removes nothing. */
  async function showPlan() {
    if (busy() !== null || plan() !== null) return;
    const session = current();
    if (session === null) return;
    go("account");
    const number = begin("plan");
    outcome.set(null);
    try {
      const answer = await session.disconnectPlan();
      if (!fresh(number) || untracked(tab) !== "account") return; // another tab shows now: the panel would not be seen
      plan.set(answer);
    } catch (error) {
      if (fresh(number)) problem.set(stopped(error));
    } finally {
      end(number);
    }
  }

  const canConfirmDisconnect = () => tab() === "account" && plan() !== null && plan()?.blocked == null && busy() === null;

  /** Disconnects. Only the confirm button and its action reach this: the panel asked first. The yes is the fingerprint of the
   * plan that the panel shows: if Rust finds other warnings when it runs, nothing is removed and the answer carries the new
   * plan, which the panel then shows. */
  async function confirmDisconnect() {
    if (!canConfirmDisconnect()) return;
    const session = current();
    if (session === null) return;
    const number = begin("disconnect");
    const shown = untracked(plan)?.fingerprint ?? "";
    try {
      const answer = await session.disconnect(shown);
      if (closed) return;
      outcome.set(answer);
      if (answer.done) {
        forget();
        options.onDisconnected();
      } else if (answer.plan != null) {
        plan.set(answer.plan); // the panel stays, with the warnings that are true now
      } else {
        problem.set(answer.problem == null ? null : { title: answer.problem.title, fix: answer.problem.fix });
        plan.set(null);
      }
    } catch (error) {
      if (!closed) problem.set(stopped(error));
    } finally {
      end(number);
    }
  }

  async function openLink(url: string) {
    linkFailed.set(false);
    try {
      await options.openLink(url);
    } catch {
      linkFailed.set(true);
    }
  }

  cleanup(() => {
    closed = true;
    token.set("");
    current()?.forgetSettings();
  });

  return {
    open: open as () => boolean,
    copy: copy as () => SettingsCopy | null,
    view: view as () => SettingsView | null,
    busy: busy as () => Busy | null,
    place: place as () => Place | null,
    tab: tab as () => Tab,
    canSwitch,
    go,
    projects: projects as () => string[],
    field: field as () => string,
    days: days as () => string,
    choices: choices as () => JiraChoices | null,
    review: review as () => ChangeReview | null,
    problem: problem as () => Notice | null,
    message: message as () => string | null,
    token: token as () => string,
    tokenResult: tokenResult as () => TokenCheck | null,
    plainOk: plainOk as () => boolean,
    discarding: discarding as () => (() => void) | null,
    plan: plan as () => DisconnectPlan | null,
    outcome: outcome as () => DisconnectOutcome | null,
    linkFailed: linkFailed as () => boolean,
    dirty,
    canEdit,
    canSave,
    canCheckToken,
    canSaveToken,
    canConfirmDisconnect,
    tokenBlocked,
    show,
    close,
    leave,
    back,
    discard,
    setField,
    setDays,
    toggleProject,
    setToken: (text: string) => {
      token.set(text);
      tokenResult.set(null);
      plainOk.set(false);
    },
    setPlainOk: (yes: boolean) => plainOk.set(yes),
    loadChoices,
    check,
    save,
    checkToken,
    saveToken,
    showPlan,
    cancelPlan: () => plan.set(null),
    confirmDisconnect,
    openLink,
    real,
  };
}

/** The state of the Settings view. */
export type Settings = ReturnType<typeof createSettings>;
