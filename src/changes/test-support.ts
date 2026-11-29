// What the change state tests share: a fake `MenuContext` that records what the screen asked of the controller, a promise that a test settles by hand, and a tick.
// NONE OF THE TESTS THAT USE IT HAS BEEN RUN.

import type { WriteAnswer } from "jira";

import type { MenuContext } from "./menu-context";
import { type ChangesScript, createChangesStandIn } from "./stand-in";

/** A promise that a test settles by hand. */
export function hold<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((ok, bad) => {
    resolve = ok;
    reject = bad;
  });
  return { promise, resolve, reject };
}

/** Lets pending promises run. */
export const tick = () => new Promise<void>((done) => void setTimeout(done, 0));
export const settleAll = async () => {
  for (let i = 0; i < 6; i++) await tick();
};

/** A stand-in and a context, with a record of what the screen asked of the window. */
export function fixture(script: ChangesScript = {}) {
  const stand = createChangesStandIn(script);
  const record = { closes: 0, opened: [] as string[], answers: [] as WriteAnswer[], said: [] as string[] };
  const ctx: MenuContext = {
    session: () => stand.session,
    close: () => void record.closes++,
    openInJira: (key) => void record.opened.push(key),
    answered: (answer) => void record.answers.push(answer),
    say: (text) => void record.said.push(text),
  };
  return { stand, ctx, record };
}
