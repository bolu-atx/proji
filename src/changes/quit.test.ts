// The question before proji quits (story 8.10). While the app listens to `quitRequest`, nothing else quits it: each request must end
// in a quit or in a question on screen.

import { expect, test } from "nsh/test";

import { createQuit, type QuitOptions } from "./quit-state";

const QUESTION = { title: "Quit before your changes are sent?", text: "Changes that still wait will not be sent." };

function make(session: QuitOptions["session"]) {
  const did: string[] = [];
  const quit = createQuit({ session, quit: () => void did.push("quit"), keep: () => void did.push("keep"), show: () => void did.push("show") });
  return { quit, did };
}
/** A session that asks `question`, and writes down when its queue is stopped. */
const asks = (question: typeof QUESTION | null | undefined, did: string[] = []) => ({ quitQuestion: () => question, stopQueue: () => void did.push("stop") });

test("with nothing to lose, no session, or a check that fails, it quits at once", () => {
  const sessions: QuitOptions["session"][] = [
    () => asks(null),
    () => asks(undefined),
    () => null,
    () => ({
      quitQuestion: () => {
        throw new Error("closed");
      },
      stopQueue: () => {
        throw new Error("closed");
      },
    }),
    () => {
      throw new Error("no session");
    },
  ];
  for (const session of sessions) {
    const { quit, did } = make(session);
    quit.requested();
    expect(did).toEqual(["quit"]);
    expect(quit.question()).toBe(null);
    expect(quit.layer()).toBe(null);
  }
});

test("with changes that wait it asks, and quits only on a yes", () => {
  const { quit, did } = make(() => asks(QUESTION));
  quit.requested();
  expect(did).toEqual(["show"]);
  expect(quit.question()).toEqual(QUESTION);
  expect(quit.layer()).toEqual({ id: "quit", allow: ["changes.escape"], exclusive: true });
  quit.quitNow();
  expect(did).toEqual(["show", "quit"]);
  expect(quit.question()).toBe(null);
});

test("the queue is stopped before each quit, and never when the person stays", () => {
  for (const question of [null, QUESTION]) {
    const order: string[] = [];
    const quit = createQuit({ session: () => asks(question, order), quit: () => void order.push("quit"), keep: () => void order.push("keep"), show: () => {} });
    if (question !== null) {
      quit.requested();
      quit.keepOpen();
      expect(order).toEqual(["keep"]);
      order.length = 0;
    }
    quit.requested();
    quit.quitNow();
    expect(order).toEqual(["stop", "quit"]);
  }
});

test("a question that cannot be shown never keeps a person from quitting", () => {
  const did: string[] = [];
  const quit = createQuit({
    session: () => asks(QUESTION, did),
    quit: () => void did.push("quit"),
    keep: () => {},
    show: () => {
      throw new Error("no window");
    },
  });
  quit.requested();
  expect(did).toEqual(["stop", "quit"]);
  expect(quit.question()).toBe(null);
});

test("asking again keeps the same question and shows the window again, and after staying it asks again", () => {
  const { quit, did } = make(() => asks(QUESTION));
  quit.requested();
  quit.requested();
  expect(did).toEqual(["show", "show"]);
  quit.keepOpen();
  expect(did).toEqual(["show", "show", "keep"]);
  expect(quit.layer()).toBe(null);
  quit.requested();
  expect(quit.question()).toEqual(QUESTION);
  quit.quitNow();
  expect(did).toEqual(["show", "show", "keep", "show", "quit"]);
});

test("an answer with no question open does nothing", () => {
  const { quit, did } = make(() => asks(QUESTION));
  quit.quitNow();
  quit.keepOpen();
  expect(did).toEqual([]);
});
