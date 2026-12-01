// The question before proji quits (story 8.10). While the app listens to `quitRequest`, nothing else quits it: each request must end
// in a quit or in a question on screen.

import { expect, test } from "nsh/test";

import { createQuit, type QuitOptions } from "./quit-state";

const QUESTION = { title: "Quit before your changes are sent?", text: "Changes that still wait will not be sent.", closeTitle: "Close the window?", closeText: "proji stays open." };
const ASKED = { leaving: "quit", title: QUESTION.title, text: QUESTION.text };

function make(session: QuitOptions["session"]) {
  const did: string[] = [];
  const quit = createQuit({ session, quit: () => void did.push("quit"), closeWindow: () => void did.push("close"), keep: () => void did.push("keep"), show: () => void did.push("show") });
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
  expect(quit.question()).toEqual(ASKED);
  expect(quit.layer()).toEqual({ id: "quit", allow: ["changes.escape"], exclusive: true });
  quit.leaveNow();
  expect(did).toEqual(["show", "quit"]);
  expect(quit.question()).toBe(null);
});

test("the queue is stopped before each quit, and never when the person stays", () => {
  for (const question of [null, QUESTION]) {
    const order: string[] = [];
    const quit = createQuit({ session: () => asks(question, order), quit: () => void order.push("quit"), closeWindow: () => {}, keep: () => void order.push("keep"), show: () => {} });
    if (question !== null) {
      quit.requested();
      quit.keepOpen();
      expect(order).toEqual(["keep"]);
      order.length = 0;
    }
    quit.requested();
    quit.leaveNow();
    expect(order).toEqual(["stop", "quit"]);
  }
});

test("a question that cannot be shown never keeps a person from quitting", () => {
  const did: string[] = [];
  const quit = createQuit({
    session: () => asks(QUESTION, did),
    quit: () => void did.push("quit"),
    closeWindow: () => {},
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
  expect(quit.question()).toEqual(ASKED);
  quit.leaveNow();
  expect(did).toEqual(["show", "show", "keep", "show", "quit"]);
});

test("an answer with no question open does nothing", () => {
  const { quit, did } = make(() => asks(QUESTION));
  quit.leaveNow();
  quit.keepOpen();
  expect(did).toEqual([]);
});

test("closing the window: at once with nothing to lose or a failed check, else only on a yes, and it never quits", () => {
  for (const session of [() => null, () => asks(null)] as QuitOptions["session"][]) {
    const { quit, did } = make(session);
    quit.closeRequested();
    expect(did).toEqual(["close"]);
  }
  const order: string[] = [];
  const { quit, did } = make(() => asks(QUESTION, order));
  quit.closeRequested();
  expect(quit.question()).toEqual({ leaving: "close", title: QUESTION.closeTitle, text: QUESTION.closeText });
  quit.keepOpen();
  expect(did).toEqual(["show"]); // no quit request was open, so none is cancelled
  quit.closeRequested();
  quit.leaveNow();
  expect(order).toEqual(["stop"]);
  expect(did).toEqual(["show", "show", "close"]);
});

test("a quit replaces the question about the window, and a close never replaces a quit", () => {
  const { quit, did } = make(() => asks(QUESTION));
  quit.closeRequested();
  quit.requested();
  expect(quit.question()).toEqual(ASKED);
  quit.closeRequested();
  expect(quit.question()).toEqual(ASKED);
  quit.leaveNow();
  expect(did).toEqual(["show", "show", "show", "quit"]);
});

test("a question about the window that cannot be shown closes it", () => {
  const did: string[] = [];
  const quit = createQuit({
    session: () => asks(QUESTION, did),
    quit: () => void did.push("quit"),
    closeWindow: () => void did.push("close"),
    keep: () => {},
    show: () => {
      throw new Error("no window");
    },
  });
  quit.closeRequested();
  expect(did).toEqual(["stop", "close"]);
  expect(quit.question()).toBe(null);
});
