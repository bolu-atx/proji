// The state of "Changes on this Jira site" in Settings (story 8.6). Rust decides everything: what is allowed, what can be chosen, what a
// choice would allow and the words (`settings/real.rs`). This keeps what is chosen and orders the calls. A yes is sent with the
// fingerprint of the review that is on screen, so it can never allow something that was not read.

import { signal, untracked } from "nsh";
import type { RealRequest, RealView } from "jira";

import type { SettingsSession } from "./controls";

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
  let serial = 0; // an answer to an older request, or to one from before the view closed, changes nothing

  async function run(step: RealRequest["step"], fingerprint: string | null = null) {
    const session = options.session();
    if (session === null) return;
    const mine = ++serial;
    busy.set(true);
    failure.set(null);
    try {
      const answer = await session.realChanges({ step, project: untracked(project), actions: untracked(actions), fingerprint });
      if (mine !== serial) return;
      view.set(answer);
    } catch (error) {
      if (mine === serial) failure.set(error instanceof Error && error.message ? error.message : "The call did not finish. Try again.");
    } finally {
      if (mine === serial) busy.set(false);
      // Also after a late or a failed answer: the file may have changed.
      if (step === "allow" || step === "off") options.changed();
    }
  }

  /** A choice that changed makes the review on screen old. */
  function edited() {
    serial++;
    busy.set(false);
    view.update((now) => (now === null ? null : { ...now, review: null, problem: null }));
  }

  const canReview = () => !busy() && view()?.canAllow === true && project() !== null && actions().length > 0;
  const canAllow = () => !busy() && view()?.review !== null && view()?.review !== undefined;

  return {
    view: view as () => RealView | null,
    project: project as () => string | null,
    actions: actions as () => string[],
    busy: busy as () => boolean,
    failure: failure as () => string | null,
    canReview,
    canAllow,
    /** "Turn off" is offered whenever something is allowed, and for a saved file that allows nothing here. */
    canOff: () => !busy() && view() !== null,
    load: () => void run("view"),
    choose(id: string) {
      project.set(id);
      edited();
    },
    toggle(word: string) {
      actions.update((now) => (now.includes(word) ? now.filter((one) => one !== word) : [...now, word]));
      edited();
    },
    review() {
      if (untracked(canReview)) void run("review");
    },
    allow() {
      const review = untracked(view)?.review;
      if (untracked(busy) || review === null || review === undefined) return;
      void run("allow", review.fingerprint);
    },
    off() {
      if (!untracked(busy)) void run("off");
    },
    /** Settings closed: nothing is kept. */
    reset() {
      serial++;
      view.set(null);
      project.set(null);
      actions.set([]);
      busy.set(false);
      failure.set(null);
    },
  };
}

export type RealChanges = ReturnType<typeof createRealChanges>;
