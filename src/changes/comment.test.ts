// The comment editor's state (story 8.3) with a stand-in for Rust. These check what TSX owns, and it is the order of the calls: a draft that loads late or
// cannot be read, edit numbers, saves one at a time and in order, a save before a post, a double post, each question and its Cancel, text edited while it is
// posted, Esc and reopening, and "never any comment text in a call that records text". The rules about the draft are Rust's (ext/jira/src/store/outbox/).
// NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";
import type { DraftRead, DraftSaved, WriteAnswer } from "jira";

import { createComposer } from "./comment-state";
import { answer, change } from "./stand-in";
import { fixture, hold, settleAll } from "./test-support";

const subject = { id: "142", key: "APP-142" };
const make = (script: Parameters<typeof fixture>[0] = {}, unclear = false) => {
  const f = fixture(script);
  const composer = createComposer(f.ctx, { unclearComment: () => Promise.resolve(unclear) });
  return { ...f, composer };
};
const saves = (stand: ReturnType<typeof fixture>["stand"]) => stand.calls.flatMap((c) => (c.name === "saveDraft" ? [c] : []));
const posts = (stand: ReturnType<typeof fixture>["stand"]) => stand.calls.flatMap((c) => (c.name === "postComment" ? [c] : []));

test("nothing can be edited before the draft loaded, and a late draft for another issue is dropped", async () => {
  const gate = hold<DraftRead>();
  const { composer } = make({ readDraft: () => gate.promise });
  composer.open(subject);
  expect(composer.phase()).toBe("loading");
  composer.setText("typed too early");
  expect(composer.text()).toBe("");
  composer.closed();
  composer.open({ id: "143", key: "APP-143" });
  gate.resolve({ issueId: "142", text: "old issue's draft", editNo: 3, problem: null });
  await settleAll();
  expect(composer.phase()).toBe("loading"); // the answer was for issue 142: dropped
  expect(composer.text()).toBe("");
});

test("a draft that cannot be read shows the problem, never lets the editor save, and can be read again", async () => {
  let fail = true;
  const { stand, composer } = make({ readDraft: (issueId) => ({ issueId, text: fail ? "" : "saved text", editNo: 4, problem: fail ? "The draft cannot be read." : null }) });
  composer.open(subject);
  await settleAll();
  expect(composer.phase()).toBe("failed");
  expect(composer.readProblem()).toBe("The draft cannot be read.");
  composer.setText("something");
  expect(composer.text()).toBe("");
  expect(await composer.flush()).toBe(true);
  expect(saves(stand)).toEqual([]); // an unread draft is never overwritten with empty text
  fail = false;
  composer.retryRead();
  await settleAll();
  expect(composer.phase()).toBe("ready");
  expect(composer.text()).toBe("saved text");
});

test("a rejected read is the same: a problem, and no save", async () => {
  const { stand, composer } = make({
    readDraft: () => {
      throw new Error("The file cannot be used.");
    },
  });
  composer.open(subject);
  await settleAll();
  expect(composer.phase()).toBe("failed");
  expect(composer.readProblem()).toBe("The file cannot be used.");
  await composer.flush();
  expect(saves(stand)).toEqual([]);
});

test("edit numbers start after the loaded one and only grow, also after a post that deleted the draft", async () => {
  const f = make();
  f.stand.setDraft("142", "start", 5);
  f.composer.open(subject);
  await settleAll();
  expect(f.composer.text()).toBe("start");
  f.composer.setText("one");
  await f.composer.flush();
  f.composer.setText("two");
  await f.composer.flush();
  expect(saves(f.stand).map((c) => c.editNo)).toEqual([6, 7]);
  // A post that is done deletes the draft in Rust: the next read says 0. The numbers still grow.
  f.composer.post();
  await settleAll();
  expect(f.stand.draft("142")).toBeUndefined();
  f.composer.closed();
  f.composer.open(subject);
  await settleAll();
  expect(f.composer.text()).toBe("");
  f.composer.setText("again");
  await f.composer.flush();
  expect(saves(f.stand).at(-1)!.editNo).toBe(8);
});

test("a save that Rust calls stale moves the counter up, keeps the text on screen, shows Rust's words, and the next save is higher", async () => {
  let call = 0;
  const f = make({
    saveDraft: (issueId, _length, editNo): DraftSaved =>
      ++call === 1 ? { issueId, saved: false, editNo: 40, stale: true, tooLong: false, text: "A newer edit is saved already." } : { issueId, saved: true, editNo, stale: false, tooLong: false, text: null },
  });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("mine");
  expect(await f.composer.flush()).toBe(false);
  expect(f.composer.saveProblem()).toBe("A newer edit is saved already.");
  expect(f.composer.text()).toBe("mine");
  expect(await f.composer.flush()).toBe(true);
  expect(saves(f.stand).map((c) => c.editNo)).toEqual([1, 41]);
});

test("a text that is too long keeps its text and Rust's words, and nothing is posted", async () => {
  const f = make({ saveDraft: (issueId, _length, editNo) => ({ issueId, saved: false, editNo, stale: false, tooLong: true, text: "The comment is too long." }) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("x".repeat(40_000));
  f.composer.post();
  await settleAll();
  expect(f.composer.saveProblem()).toBe("The comment is too long.");
  expect(f.composer.text().length).toBe(40_000);
  expect(posts(f.stand)).toEqual([]);
  expect(f.composer.posting()).toBe(false);
});

test("saves go out one at a time and in order, and a save of an unchanged text sends nothing", async () => {
  const gates = [hold<DraftSaved>(), hold<DraftSaved>()];
  let at = 0;
  const f = make({ saveDraft: () => gates[at++]!.promise });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("a");
  const first = f.composer.flush();
  await settleAll();
  f.composer.setText("ab");
  const second = f.composer.flush(); // queued behind the first: it cannot start yet
  await settleAll();
  expect(saves(f.stand).length).toBe(1);
  gates[0]!.resolve({ issueId: "142", saved: true, editNo: 1, stale: false, tooLong: false });
  await settleAll();
  expect(saves(f.stand).length).toBe(2);
  gates[1]!.resolve({ issueId: "142", saved: true, editNo: 2, stale: false, tooLong: false });
  expect(await first).toBe(true);
  expect(await second).toBe(true);
  expect(saves(f.stand).map((c) => c.editNo)).toEqual([1, 2]);
  await f.composer.flush(); // nothing changed
  expect(saves(f.stand).length).toBe(2);
});

test("typing saves after a pause, not at every key", async () => {
  const f = make();
  f.composer.open(subject);
  await settleAll();
  for (const text of ["h", "he", "hel", "hell", "hello"]) f.composer.setText(text);
  expect(saves(f.stand).length).toBe(0);
  await new Promise((done) => setTimeout(done, 900));
  expect(saves(f.stand).length).toBe(1);
  expect(f.stand.draft("142")?.text).toBe("hello");
});

test("a post waits for the newest text to be saved, and an edit made while it saves is saved first", async () => {
  const gate = hold<DraftSaved>();
  let at = 0;
  const f = make({ saveDraft: (issueId, _length, editNo) => (at++ === 0 ? gate.promise : { issueId, saved: true, editNo, stale: false, tooLong: false }) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("first");
  f.composer.post();
  await settleAll();
  expect(posts(f.stand)).toEqual([]); // still saving
  f.composer.setText("first, then more");
  gate.resolve({ issueId: "142", saved: true, editNo: 1, stale: false, tooLong: false });
  await settleAll();
  expect(saves(f.stand).length).toBe(2);
  expect(posts(f.stand).length).toBe(1);
  expect(f.stand.names().lastIndexOf("saveDraft")).toBeLessThan(f.stand.names().indexOf("postComment"));
});

test("if the save before a post fails, nothing is posted", async () => {
  const f = make({
    saveDraft: () => {
      throw new Error("The draft could not be saved.");
    },
  });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("text");
  f.composer.post();
  await settleAll();
  expect(posts(f.stand)).toEqual([]);
  expect(f.composer.posting()).toBe(false);
  expect(f.composer.saveProblem()).toBe("The draft could not be saved.");
});

test("a second post while one runs is ignored", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: () => gate.promise });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("text");
  f.composer.post();
  f.composer.post();
  f.composer.post();
  await settleAll();
  expect(posts(f.stand).length).toBe(1);
  gate.resolve(answer("142", "done"));
  await settleAll();
});

test("only a done answer clears the editor, and every other answer keeps the text", async () => {
  for (const kind of ["rejected", "notSent", "unclear", "notMade", "closed"] as const) {
    const f = make({ postComment: (issueId) => answer(issueId, kind, "Words", "Rust's words") });
    f.composer.open(subject);
    await settleAll();
    f.composer.setText("keep me");
    f.composer.post();
    await settleAll();
    expect(f.composer.text()).toBe("keep me");
    expect(f.composer.result()?.kind).toBe(kind);
    expect(f.record.closes).toBe(0);
  }
  const done = make();
  done.composer.open(subject);
  await settleAll();
  done.composer.setText("posted");
  done.composer.post();
  await settleAll();
  expect(done.composer.text()).toBe("");
  expect(done.record.closes).toBe(1);
});

test("text edited after it was sent is kept when the post is done, and saved as a new draft", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: () => gate.promise });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("sent text");
  f.composer.post();
  await settleAll();
  f.composer.setText("sent text and an edit after");
  gate.resolve(answer("142", "done"));
  await settleAll();
  expect(f.composer.text()).toBe("sent text and an edit after");
  expect(f.record.closes).toBe(0);
  expect(f.record.answers.length).toBe(1);
});

test("needsConfirmation asks in Rust's words, Cancel sends nothing, and a yes sends acceptUnchecked once and is never kept", async () => {
  let asks = 0;
  const f = make({
    postComment: (issueId, unchecked) => (unchecked ? answer(issueId, "done") : (asks++, answer(issueId, "needsConfirmation", "proji cannot check this comment later", "Post anyway only if you accept that."))),
  });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("text");
  f.composer.post();
  await settleAll();
  expect(f.composer.question()).toEqual({ kind: "unchecked", title: "proji cannot check this comment later", whatToDo: "Post anyway only if you accept that." });
  f.composer.cancelQuestion();
  expect(f.composer.question()).toBeNull();
  expect(f.composer.posting()).toBe(false);
  expect(posts(f.stand).map((c) => [c.acceptUnchecked, c.acceptRepost])).toEqual([[false, false]]); // Cancel sent nothing more
  f.composer.post();
  await settleAll();
  expect(posts(f.stand).at(-1)).toMatchObject({ acceptUnchecked: false, acceptRepost: false }); // the old yes was not kept
  f.composer.confirm();
  await settleAll();
  expect(posts(f.stand).at(-1)).toMatchObject({ acceptUnchecked: true, acceptRepost: false });
  expect(asks).toBe(2);
});

test("a refused post of a draft with an unclear post is the repost question: a separate yes, and acceptUnchecked stays false", async () => {
  const f = make(
    {
      postComment: (issueId, _unchecked, repost) =>
        repost ? answer(issueId, "done") : answer(issueId, "notSent", "Post again?", "An earlier post of this comment is unclear. Check it or close it first, or post again anyway."),
    },
    true,
  );
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("text");
  f.composer.post();
  await settleAll();
  expect(f.composer.question()?.kind).toBe("repost");
  expect(f.composer.question()?.title).toBe("Post again?");
  f.composer.confirm();
  await settleAll();
  expect(posts(f.stand).at(-1)).toMatchObject({ acceptUnchecked: false, acceptRepost: true });
  expect(f.record.closes).toBe(1);
});

test("a refused post with no unclear comment is only an answer: no question", async () => {
  const f = make({ postComment: (issueId) => answer(issueId, "notSent", "The comment cannot be posted", "Write some text.") }, false);
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("text");
  f.composer.post();
  await settleAll();
  expect(f.composer.question()).toBeNull();
  expect(f.composer.result()?.title).toBe("The comment cannot be posted");
});

test("Esc saves the draft, then closes; if the save failed the first Esc says so and the second closes", async () => {
  let fail = false;
  const f = make({ saveDraft: (issueId, _l, editNo) => (fail ? { issueId, saved: false, editNo, stale: false, tooLong: false, text: "Not saved." } : { issueId, saved: true, editNo, stale: false, tooLong: false }) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("draft");
  await f.composer.requestClose();
  expect(f.record.closes).toBe(1);
  expect(f.stand.draft("142")?.text).toBe("draft"); // the draft is kept
  f.composer.closed();
  f.composer.open(subject);
  await settleAll();
  expect(f.composer.text()).toBe("draft"); // reopened: the draft is back
  fail = true;
  f.composer.setText("draft 2");
  await f.composer.requestClose();
  expect(f.record.closes).toBe(1);
  expect(f.composer.closeBlocked()).toBe(true);
  await f.composer.requestClose();
  expect(f.record.closes).toBe(2);
});

test("a real site: the editor says posting is not available before anything is typed, drafts are still saved, and a post sends nothing", async () => {
  const f = make({ available: { available: false, text: "Changes to Jira are not available yet." } });
  f.composer.open(subject);
  expect(f.composer.notAvailable()).toContain("not available"); // before the draft even loaded
  await settleAll();
  f.composer.setText("draft only");
  await f.composer.flush();
  expect(f.stand.draft("142")?.text).toBe("draft only");
  f.composer.post();
  await settleAll();
  expect(posts(f.stand)).toEqual([]);
  expect(f.composer.canPost()).toBe(false);
});

test("the stand-in never keeps comment text: a recorded call has only its length", async () => {
  const f = make();
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("secret words");
  await f.composer.flush();
  expect(JSON.stringify(f.stand.calls)).not.toContain("secret");
  expect(JSON.stringify(change("l1", "142", "comment", "unclear"))).not.toContain("secret");
});
