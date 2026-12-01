// The state of "Changes on this Jira site" in Settings (story 8.6). Rust decides everything: what is allowed, what can be chosen, what a
// choice would allow and the words (`settings/real.rs`). This keeps what is chosen and orders the calls. A yes is sent with the
// fingerprint of the review that is on screen, so it can never allow something that was not read.
//
// While something is allowed, the form shows only after "Change what's allowed", and it starts with what is allowed now.

import { signal, untracked } from "nsh";
import type { RealRequest, RealView } from "jira";

import type { SettingsSession } from "./controls";

const noop = () => {};

export function createRealChanges(options: {
  session: () => SettingsSession | null;
  /** Something may be allowed or not any more: the change screens look again. */
  changed: () => void;
}) {
  const view = signal<RealView | null>(null);
  const project = signal<string | null>(null);
  const actions = signal<string[]>([]);
  const busy = signal(false);
  const failure = signal<string | null>(null);
  const editing = signal(false);
  let writing = false; // the answer to a yes or to "Turn off" says what is allowed now, so nothing may drop it
  let lastWrite: Promise<void> = Promise.resolve();
  let serial = 0; // an answer to an older request, or to one from before the view closed, changes nothing

  async function run(step: RealRequest["step"], fingerprint: string | null = null) {
    const session = options.session();
    if (session === null) return;
    const mine = ++serial;
    const request: RealRequest = { step, project: untracked(project), actions: untracked(actions), fingerprint };
    const writes = step === "allow" || step === "off";
    writing = writes;
    busy.set(true);
    failure.set(null);
    // A look never overtakes a change of the file, also when Settings closed and opened again in between.
    const before = lastWrite;
    const call = (async () => {
      await before;
      return session.realChanges(request);
    })();
    if (writes) lastWrite = call.then(noop, noop);
    try {
      const answer = await call;
      if (mine !== serial) return;
      view.set(answer);
      if (writes && answer.problem == null) clear();
    } catch (error) {
      if (mine !== serial) return;
      failure.set(error instanceof Error && error.message ? error.message : "The call did not finish. Try again.");
      if (writes) await lookAgain(session, mine);
    } finally {
      if (mine === serial) {
        writing = false;
        busy.set(false);
      }
      // Also after a late or a failed answer: the file may have changed.
      if (writes) options.changed();
    }
  }

  /** A change that failed can still have changed the file. So what shows is not true any more, and only a new look says what is. */
  async function lookAgain(session: SettingsSession, mine: number) {
    view.set(null);
    clear();
    try {
      const answer = await session.realChanges({ step: "view", project: null, actions: [], fingerprint: null });
      if (mine === serial) view.set(answer);
    } catch {
      // Nothing is known. The failure shows, and "Turn off" is still there.
    }
  }

  /** Closes the form and forgets the choice. */
  function clear() {
    editing.set(false);
    project.set(null);
    actions.set([]);
  }

  /** A choice that changed makes the review on screen old. */
  function edited() {
    serial++;
    busy.set(false);
    view.update((now) => (now === null ? null : { ...now, review: null, problem: null }));
  }

  const formShows = () => view()?.canAllow === true && (view()?.on !== true || editing());
  const canEdit = () => !busy() && view()?.canAllow === true && view()?.on === true && !editing();
  const canReview = () => !busy() && formShows() && project() !== null && actions().length > 0;
  const canAllow = () => !busy() && formShows() && view()?.review !== null && view()?.review !== undefined;

  return {
    view: view as () => RealView | null,
    project: project as () => string | null,
    actions: actions as () => string[],
    busy: busy as () => boolean,
    failure: failure as () => string | null,
    editing: editing as () => boolean,
    formShows,
    canEdit,
    canReview,
    canAllow,
    /** "Turn off" is offered whenever something is allowed, and for a saved file that allows nothing here. */
    canOff: () => !busy() && (view() !== null || failure() !== null),
    load: () => void run("view"),
    /** "Change what's allowed": the form, with what is allowed now. It changes nothing by itself. */
    edit() {
      const now = untracked(view);
      if (now === null || !untracked(canEdit)) return;
      project.set(now.allowedProject ?? null);
      actions.set([...now.allowedActions]);
      editing.set(true);
      edited();
    },
    /** Closes the form. A review that is open or on its way is dropped. What is allowed stays. False if it did nothing:
     * a change is being saved, or there is no form yet. */
    cancel(): boolean {
      if (writing || untracked(view) === null) return false;
      clear();
      edited();
      return true;
    },
    choose(id: string) {
      if (writing) return;
      project.set(id);
      edited();
    },
    toggle(word: string) {
      if (writing) return;
      actions.update((now) => (now.includes(word) ? now.filter((one) => one !== word) : [...now, word]));
      edited();
    },
    review() {
      if (untracked(canReview)) void run("review");
    },
    allow() {
      const review = untracked(view)?.review;
      if (!untracked(canAllow) || review === null || review === undefined) return;
      void run("allow", review.fingerprint);
    },
    off() {
      if (!untracked(busy)) void run("off");
    },
    /** Settings closed: nothing is kept. */
    reset() {
      serial++;
      writing = false;
      view.set(null);
      clear();
      busy.set(false);
      failure.set(null);
    },
  };
}

export type RealChanges = ReturnType<typeof createRealChanges>;
