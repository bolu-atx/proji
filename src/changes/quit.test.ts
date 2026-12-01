// The question before proji quits (story 8.10). While the app listens to `quitRequest`, nothing else quits it: each request must end
// in a quit or in a question on screen.

import { expect, test } from "nsh/test";

import { createQuit, type QuitOptions } from "./quit-state";

const QUESTION = { title: "Quit before your changes are sent?", text: "Changes that still wait will not be sent." };

function make(session: QuitOptions["session"]) {
  const did: string[] = [];
  const quit = createQuit({ session, quit: () => void did.push("quit"), keep: () => void did.push("keep") });
  return { quit, did };
}

test("with nothing to lose, no session, or a check that fails, it quits at once", () => {
  const sessions: QuitOptions["session"][] = [
    () => ({ quitQuestion: () => null }),
    () => ({ quitQuestion: () => undefined }),
    () => null,
    () => ({
      quitQuestion: () => {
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
  const { quit, did } = make(() => ({ quitQuestion: () => QUESTION }));
  quit.requested();
  expect(did).toEqual([]);
  expect(quit.question()).toEqual(QUESTION);
  expect(quit.layer()).toEqual({ id: "quit", allow: ["changes.escape"] });
  quit.quitNow();
  expect(did).toEqual(["quit"]);
  expect(quit.question()).toBe(null);
});

test("asking again keeps the same question, and after staying it asks again", () => {
  const { quit, did } = make(() => ({ quitQuestion: () => QUESTION }));
  quit.requested();
  quit.requested();
  expect(did).toEqual([]);
  quit.keepOpen();
  expect(did).toEqual(["keep"]);
  expect(quit.layer()).toBe(null);
  quit.requested();
  expect(quit.question()).toEqual(QUESTION);
  quit.quitNow();
  expect(did).toEqual(["keep", "quit"]);
});

test("an answer with no question open does nothing", () => {
  const { quit, did } = make(() => ({ quitQuestion: () => QUESTION }));
  quit.quitNow();
  quit.keepOpen();
  expect(did).toEqual([]);
});
