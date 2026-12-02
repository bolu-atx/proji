// The comment editor's state (story 8.3) with a stand-in for Rust. These check what TSX owns, and it is the order of the calls: a draft that loads late or
// cannot be read, edit numbers, saves one at a time and in order, a save before a post, the lock while posting, one post at a time, each question and its
// Cancel, `stale`, Esc and reopening, and "never any comment text in a call that records text". The rules about the draft are Rust's
// (ext/jira/src/store/outbox/). NONE OF THESE TESTS HAS BEEN RUN.

import { expect, test } from "nsh/test";
import type { DraftRead, DraftSaved, WriteAnswer } from "jira";

import { createComposer } from "./comment-state";
import { answer } from "./stand-in";
import { fixture, hold, settleAll } from "./test-support";

const subject = { id: "142", key: "APP-142" };
const other = { id: "143", key: "APP-143" };
const make = (script: Parameters<typeof fixture>[0] = {}) => {
  const f = fixture(script);
  const composer = createComposer(f.ctx);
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
  composer.open(other);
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
  // A post that is done (the stand-in deletes the draft then, as Rust does in the commit of `Done`).
  const f = make({ postComment: (issueId) => answer(issueId, "done", "Posted", "Nothing more to do.") });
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

// ---- 1. one editor object for each open editor -------------------------------------------------------------------------------

test("a late done of A never clears B's text, saves or closes B", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: () => gate.promise });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("A's text");
  f.composer.post();
  await settleAll();
  f.composer.closed(); // A closed while its post runs
  f.composer.open(other);
  await settleAll();
  f.composer.setText("B's text");
  const before = saves(f.stand).length;
  gate.resolve(answer("142", "done"));
  await settleAll();
  expect(f.composer.text()).toBe("B's text");
  expect(f.composer.phase()).toBe("ready");
  expect(f.record.closes).toBe(0);
  expect(saves(f.stand).length).toBe(before); // no save of B, and no old one counted for B
  expect(f.record.answers.length).toBe(1); // the answer went to the general path
});

test("a late question of A never opens in B, and a yes never posts B with A's yes", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: () => gate.promise });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("A's text");
  f.composer.post();
  await settleAll();
  f.composer.closed();
  f.composer.open(other);
  await settleAll();
  f.composer.setText("B's text");
  gate.resolve(answer("142", "needsConfirmation", "Cannot check", "Post anyway.", { question: "unchecked" }));
  await settleAll();
  expect(f.composer.question()).toBeNull();
  f.composer.confirm(); // nothing to confirm
  await settleAll();
  expect(posts(f.stand).map((c) => [c.issueId, c.acceptUnchecked])).toEqual([["142", false]]);
});

test("a late refusal or error of A is only the general result: B's text stays and nothing is said in B", async () => {
  for (const ending of ["refused", "error"] as const) {
    const gate = hold<WriteAnswer>();
    const f = make({ postComment: () => gate.promise });
    f.composer.open(subject);
    await settleAll();
    f.composer.setText("A's text");
    f.composer.post();
    await settleAll();
    f.composer.closed();
    f.composer.open(other);
    await settleAll();
    f.composer.setText("B's text");
    if (ending === "refused") gate.resolve(answer("142", "notSent", "Not sent", "Nothing was sent."));
    else gate.reject(new Error("The request did not finish."));
    await settleAll();
    expect(f.composer.text()).toBe("B's text");
    expect(f.composer.saveProblem()).toBeNull();
    expect(f.composer.result()).toBeNull();
  }
});

test("a late save of A does not move B's numbers, and B is still saved later", async () => {
  const gate = hold<DraftSaved>();
  let call = 0;
  const f = make({ saveDraft: (issueId, _length, editNo) => (++call === 1 ? gate.promise : { issueId, saved: true, editNo, stale: false, tooLong: false }) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("A's text");
  const saving = f.composer.flush();
  f.composer.closed();
  f.composer.open(other);
  await settleAll();
  f.composer.setText("B's text");
  gate.resolve({ issueId: "142", saved: true, editNo: 1, stale: false, tooLong: false });
  await saving;
  expect(await f.composer.flush()).toBe(true);
  expect(saves(f.stand).map((c) => [c.issueId, c.editNo])).toEqual([["142", 1], ["143", 1]]);
  expect(f.stand.draft("143")?.text).toBe("B's text");
  expect(f.composer.unsaved()).toBe(false); // A's save did not count for B
});

test("close and reopen A while its save runs: the read waits for the save, and the newest text shows", async () => {
  const gate = hold<DraftSaved>();
  let call = 0;
  const f = make({ saveDraft: (issueId, _length, editNo) => (++call === 1 ? gate.promise : { issueId, saved: true, editNo, stale: false, tooLong: false }) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("old");
  const saving = f.composer.flush();
  f.composer.closed();
  f.composer.open(subject); // reopened while the save of "old" runs
  await settleAll();
  expect(f.stand.names().filter((name) => name === "readDraft").length).toBe(1); // the first read only: the reopen waits
  gate.resolve({ issueId: "142", saved: true, editNo: 1, stale: false, tooLong: false });
  await saving;
  await settleAll();
  expect(f.composer.text()).toBe("old"); // the saved text, read after the save
  expect(saves(f.stand).map((c) => c.editNo)).toEqual([1]); // the old text is never saved again
});

// ---- 2/3. the save queue, and the lock while posting --------------------------------------------------------------------------

test("a post waits for the newest text to be saved, and the text is locked from the press", async () => {
  const gate = hold<DraftSaved>();
  let at = 0;
  const f = make({ saveDraft: (issueId, _length, editNo) => (at++ === 0 ? gate.promise : { issueId, saved: true, editNo, stale: false, tooLong: false }) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("first");
  f.composer.post();
  await settleAll();
  expect(f.composer.locked()).toBe(true); // from the press on
  expect(f.composer.canPost()).toBe(false);
  f.composer.setText("typed while posting"); // ignored: no autosave, and the sent text is the text on screen
  expect(f.composer.text()).toBe("first");
  expect(posts(f.stand)).toEqual([]); // still saving
  gate.resolve({ issueId: "142", saved: true, editNo: 1, stale: false, tooLong: false });
  await settleAll();
  expect(saves(f.stand).length).toBe(1);
  expect(posts(f.stand).length).toBe(1);
  expect(f.stand.names().lastIndexOf("saveDraft")).toBeLessThan(f.stand.names().indexOf("postComment"));
});

test("if the save before a post fails, nothing is posted and the editor unlocks", async () => {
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
  expect(f.composer.locked()).toBe(false);
  expect(f.composer.saveProblem()).toBe("The draft could not be saved.");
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
  expect(f.composer.locked()).toBe(false);
});

test("one post at a time, also across issues: the second editor's Post is disabled with fixed words", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: (issueId) => (issueId === "142" ? gate.promise : answer(issueId, "done")) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("A");
  f.composer.post();
  await settleAll();
  f.composer.closed();
  f.composer.open(other);
  await settleAll();
  f.composer.setText("B");
  expect(f.composer.canPost()).toBe(false);
  expect(f.composer.postBusy()).toContain("being posted");
  f.composer.post();
  await settleAll();
  expect(posts(f.stand).map((c) => c.issueId)).toEqual(["142"]);
  gate.resolve(answer("142", "done"));
  await settleAll();
  expect(f.composer.canPost()).toBe(true);
  expect(f.composer.postBusy()).toBeNull();
});

test("reopening the issue whose post runs shows posting, locked, and reads the draft again when the answer comes", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: () => gate.promise });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("being posted");
  f.composer.post();
  await settleAll();
  f.composer.closed();
  f.composer.open(subject);
  expect(f.composer.phase()).toBe("posting");
  expect(f.composer.setText("ignored") ?? f.composer.text()).toBe("");
  expect(f.composer.locked()).toBe(true);
  const reads = f.stand.names().filter((name) => name === "readDraft").length;
  gate.resolve(answer("142", "done"));
  await settleAll();
  expect(f.stand.names().filter((name) => name === "readDraft").length).toBeGreaterThan(reads); // read again from Rust
  expect(f.composer.phase()).toBe("ready");
  expect(f.composer.text()).toBe(""); // Rust deleted the posted draft
});

test("every way that a post ends unlocks the text: done, refused, error, and Cancel to the question", async () => {
  for (const ending of ["done", "notSent", "error"] as const) {
    const f = make({
      postComment: (issueId) => {
        if (ending === "error") throw new Error("The request did not finish.");
        return answer(issueId, ending);
      },
    });
    f.composer.open(subject);
    await settleAll();
    f.composer.setText("text");
    f.composer.post();
    await settleAll();
    expect(f.composer.locked()).toBe(false);
    expect(f.composer.postBusy()).toBeNull();
  }
  const asked = make({ postComment: (issueId) => answer(issueId, "needsConfirmation", "Cannot check", "Post anyway.", { question: "unchecked" }) });
  asked.composer.open(subject);
  await settleAll();
  asked.composer.setText("text");
  asked.composer.post();
  await settleAll();
  expect(asked.composer.locked()).toBe(true); // locked while the question is open
  asked.composer.cancelQuestion();
  expect(asked.composer.locked()).toBe(false);
  expect(asked.composer.text()).toBe("text");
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
  const done = make({ postComment: (issueId) => answer(issueId, "done", "Posted", "Nothing more to do.") });
  done.composer.open(subject);
  await settleAll();
  done.composer.setText("posted");
  done.composer.post();
  await settleAll();
  expect(done.composer.text()).toBe("");
  expect(done.record.closes).toBe(1);
});

test("a queued post closes the editor and saves no newer draft, so the queued text still matches", async () => {
  // Story 8.10: Rust sends the exact draft that was posted, only if the saved draft is still it.
  const f = make();
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("queued text");
  f.composer.post();
  await settleAll();
  expect(f.composer.result()?.kind).toBe("queued");
  expect(f.record.closes).toBe(1);
  const calls = f.stand.calls;
  const posted = calls.findIndex((call) => call.name === "postComment");
  expect(posted).toBeGreaterThan(-1);
  expect(calls.slice(posted + 1).some((call) => call.name === "saveDraft")).toBe(false);
});

// ---- 4. a stale save ----------------------------------------------------------------------------------------------------------

test("stale stops every automatic save, posts nothing, and the first Esc says the text is not saved", async () => {
  const f = make({
    saveDraft: (issueId) => ({ issueId, saved: false, editNo: 40, stale: true, tooLong: false, text: "A newer draft is saved." }),
  });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("mine");
  expect(await f.composer.flush()).toBe(false);
  expect(f.composer.stale()).toBe(true);
  expect(f.composer.saveProblem()).toBe("A newer draft is saved.");
  f.composer.setText("mine, typed after the stale answer"); // typing works, and nothing is saved
  await settleAll();
  expect(f.composer.text()).toBe("mine, typed after the stale answer");
  expect(await f.composer.flush()).toBe(false);
  f.composer.post();
  await settleAll();
  expect(posts(f.stand)).toEqual([]);
  expect(saves(f.stand).length).toBe(1); // no save at all after the stale answer
  await f.composer.requestClose();
  expect(f.record.closes).toBe(0);
  expect(f.composer.closeBlocked()).toBe(true);
  await f.composer.requestClose();
  expect(f.record.closes).toBe(1);
});

test("stale offers both choices: the saved draft replaces the text, or this text is saved above Rust's number", async () => {
  let stale = true;
  const f = make({
    saveDraft: (issueId, length, editNo) =>
      // Rust says stale only if the sent number is not above its own (store/outbox/drafts.rs: `excluded.edit_no > drafts.edit_no`): we sent 41, so Rust has 41 or more.
      stale ? { issueId, saved: false, editNo: 41, stale: true, tooLong: false, text: "A newer draft is saved." } : { issueId, saved: true, editNo, stale: false, tooLong: false },
  });
  f.stand.setDraft("142", "saved by another window", 40);
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("mine");
  await f.composer.flush();
  expect(f.composer.stale()).toBe(true);
  // "Use the saved draft": read again, and replace the text on screen.
  f.composer.useSavedDraft();
  await settleAll();
  expect(f.composer.text()).toBe("saved by another window");
  expect(f.composer.stale()).toBe(false);
  // "Keep this text": saved with a number above Rust's, as an explicit choice.
  stale = false;
  await f.composer.flush();
  expect(saves(f.stand).length).toBe(1);
  f.composer.setText("mine again");
  await f.composer.flush();
  expect(saves(f.stand).at(-1)!.editNo).toBe(42); // above Rust's 41, and 41 is never sent twice
  expect(f.stand.draft("142")?.text).toBe("mine again");
});

// ---- 5. which question -------------------------------------------------------------------------------------------------------

test("each question sends only its own flag, and a yes is never kept for the next post", async () => {
  let asks = 0;
  const f = make({
    postComment: (issueId, unchecked, repost) => {
      if (unchecked || repost) return answer(issueId, "done");
      asks++;
      return answer(issueId, "needsConfirmation", "proji cannot check this comment later", "Post anyway only if you accept that.", { question: "unchecked" });
    },
  });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("text");
  f.composer.post();
  await settleAll();
  expect(f.composer.question()).toEqual({ kind: "unchecked", title: "proji cannot check this comment later", whatToDo: "Post anyway only if you accept that." });
  f.composer.cancelQuestion();
  expect(f.composer.question()).toBeNull();
  expect(posts(f.stand).map((c) => [c.acceptUnchecked, c.acceptRepost])).toEqual([[false, false]]); // Cancel sent nothing more
  f.composer.post();
  await settleAll();
  expect(posts(f.stand).at(-1)).toMatchObject({ acceptUnchecked: false, acceptRepost: false }); // the old yes was not kept
  f.composer.confirm();
  await settleAll();
  expect(posts(f.stand).at(-1)).toMatchObject({ acceptUnchecked: true, acceptRepost: false });
  expect(asks).toBe(2);
});

test("the repost question is Rust's typed field: a yes sends only acceptRepost", async () => {
  const f = make({
    postComment: (issueId, _unchecked, repost) => (repost ? answer(issueId, "done") : answer(issueId, "needsConfirmation", "Post again?", "An earlier post of this comment is unclear.", { question: "repost" })),
  });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("text");
  f.composer.post();
  await settleAll();
  expect(f.composer.question()?.kind).toBe("repost");
  f.composer.confirm();
  await settleAll();
  expect(posts(f.stand).at(-1)).toMatchObject({ acceptUnchecked: false, acceptRepost: true });
  expect(f.record.closes).toBe(1);
});

test("a refusal with no question is only an answer: busy, a closed gate and an unclear change for another field ask nothing", async () => {
  for (const title of ["Another change is being sent", "Sync is holding requests", "Post again?", "An unclear change stands in the way"]) {
    const f = make({ postComment: (issueId) => answer(issueId, "notSent", title, "Nothing was sent.") });
    f.composer.open(subject);
    await settleAll();
    f.composer.setText("text");
    f.composer.post();
    await settleAll();
    expect(f.composer.question()).toBeNull(); // no word is ever compared
    expect(f.composer.result()?.title).toBe(title);
    expect(f.composer.locked()).toBe(false);
  }
});

// ---- the rest ----------------------------------------------------------------------------------------------------------------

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
});

// ---- a post that outlives its editor: the one-post rule, and the reopened editor --------------------------------------------

test("a post that ended while its editor was closed clears the one-post rule: B can post", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: (issueId) => (issueId === "142" ? gate.promise : answer(issueId, "done")) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("A's text");
  f.composer.post();
  await settleAll();
  f.composer.closed();
  f.composer.open(other);
  await settleAll();
  f.composer.setText("B's text");
  expect(f.composer.canPost()).toBe(false); // still one post, for any issue
  gate.resolve(answer("142", "done"));
  await settleAll();
  expect(f.composer.postBusy()).toBeNull(); // the answer ended the run, though its editor was gone
  expect(f.composer.canPost()).toBe(true);
  f.composer.post();
  await settleAll();
  expect(posts(f.stand).map((c) => c.issueId)).toEqual(["142", "143"]);
  expect(f.composer.text()).toBe(""); // B's own done: only B's editor is cleared
});

test("a post that failed while its editor was closed clears the one-post rule too", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: (issueId) => (issueId === "142" ? gate.promise : answer(issueId, "done")) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("A's text");
  f.composer.post();
  await settleAll();
  f.composer.closed();
  f.composer.open(other);
  await settleAll();
  f.composer.setText("B's text");
  gate.reject(new Error("The request did not finish."));
  await settleAll();
  expect(f.composer.postBusy()).toBeNull();
  expect(f.composer.canPost()).toBe(true);
  expect(f.composer.saveProblem()).toBeNull(); // the failure belonged to A
  f.composer.post();
  await settleAll();
  expect(posts(f.stand).map((c) => c.issueId)).toEqual(["142", "143"]);
});

test("closing the editor of an open question is a NO, and it clears the one-post rule", async () => {
  const f = make({ postComment: (issueId) => (issueId === "142" ? answer(issueId, "needsConfirmation", "Post anyway?", "An earlier post is unclear.", { question: "unchecked" }) : answer(issueId, "done")) });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("A's text");
  f.composer.post();
  await settleAll();
  expect(f.composer.question()?.kind).toBe("unchecked");
  expect(f.composer.postBusy()).toContain("being posted");
  f.composer.closed(); // the question goes with its editor: nothing is sent
  expect(f.composer.postBusy()).toBeNull();
  f.composer.open(other);
  await settleAll();
  f.composer.setText("B's text");
  expect(f.composer.canPost()).toBe(true);
  f.composer.post();
  await settleAll();
  expect(posts(f.stand).map((c) => [c.issueId, c.acceptUnchecked])).toEqual([["142", false], ["143", false]]);
});

test("a reopened editor whose post ended as refused leaves posting, unlocks, and shows Rust's draft", async () => {
  const gate = hold<WriteAnswer>();
  const f = make({ postComment: () => gate.promise });
  f.stand.setDraft("142", "A's text", 1);
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("A's text");
  f.composer.post();
  await settleAll();
  f.composer.closed();
  f.composer.open(subject); // reopened while the post runs
  expect(f.composer.phase()).toBe("posting");
  expect(f.composer.locked()).toBe(true);
  gate.resolve(answer("142", "notSent", "Not sent", "Another change is being sent."));
  await settleAll();
  expect(f.composer.phase()).toBe("ready"); // it left posting
  expect(f.composer.locked()).toBe(false);
  expect(f.composer.text()).toBe("A's text"); // read again from Rust, nothing assumed from memory
  expect(f.composer.result()?.title).toBe("Not sent");
});

// ---- a stale save whose new read fails -----------------------------------------------------------------------------------

test("a stale save, then a failed 'Use the saved draft': nothing is saved, and reading again works", async () => {
  let stale = true;
  let readFails = false;
  const f = make({
    saveDraft: (issueId, _length, editNo) =>
      stale ? { issueId, saved: false, editNo: 41, stale: true, tooLong: false, text: "A newer draft is saved." } : { issueId, saved: true, editNo, stale: false, tooLong: false },
    readDraft: (issueId) => (readFails ? { issueId, text: "", editNo: 0, problem: "The draft cannot be read." } : { issueId, text: "saved by another window", editNo: 40, problem: null }),
  });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("mine");
  expect(await f.composer.flush()).toBe(false);
  expect(f.composer.stale()).toBe(true);
  readFails = true;
  // "Use the saved draft": the read fails. `stale` stays on, so nothing may save the old text.
  f.composer.useSavedDraft();
  await settleAll();
  expect(f.composer.phase()).toBe("failed");
  expect(f.composer.readProblem()).toBe("The draft cannot be read.");
  expect(await f.composer.flush()).toBe(false);
  await new Promise((done) => setTimeout(done, 900)); // the typing timer would have fired by now
  expect(saves(f.stand).length).toBe(1); // the stale one only: the flush and the timer saved nothing
  await f.composer.requestClose();
  expect(f.record.closes).toBe(1); // a failed read closes without saving
  expect(saves(f.stand).length).toBe(1);
  // "Read again" works: the saved draft replaces the text, `stale` goes, and saving works again.
  f.composer.open(subject);
  await settleAll();
  readFails = false;
  f.composer.retryRead();
  await settleAll();
  expect(f.composer.phase()).toBe("ready");
  expect(f.composer.stale()).toBe(false);
  expect(f.composer.text()).toBe("saved by another window");
  stale = false;
  f.composer.setText("after the read");
  expect(await f.composer.flush()).toBe(true);
  expect(saves(f.stand).at(-1)!.editNo).toBe(42); // the read said 40, we sent 41 (stale, Rust has 41), so the next is above both
  expect(f.stand.draft("142")?.text).toBe("after the read");
});

test("an error after the post was sent never says that nothing was sent, on screen or after the editor closed", async () => {
  const f = make({ postComment: () => { throw new Error("The test server broke."); } });
  f.composer.open(subject);
  await settleAll();
  f.composer.setText("text");
  f.composer.post();
  await settleAll();
  expect(f.composer.result()?.kind).toBe("unclear");
  expect(f.composer.result()?.whatToDo).toContain("The result is not known");
  expect(f.record.answers.map((one) => one.kind)).toEqual(["unclear"]);
  const gate = hold<WriteAnswer>();
  const late = make({ postComment: () => gate.promise });
  late.composer.open(subject);
  await settleAll();
  late.composer.setText("text");
  late.composer.post();
  await settleAll();
  late.composer.closed();
  gate.reject(new Error("The test server broke."));
  await settleAll();
  expect(late.record.said.length).toBe(1);
  expect(late.record.said[0]).toContain("The result is not known");
});

test("an answer that comes after the editor closed is said, whatever its kind", async () => {
  for (const kind of ["unclear", "rejected", "notSent", "needsConfirmation"] as const) {
    const gate = hold<WriteAnswer>();
    const f = make({ postComment: () => gate.promise });
    f.composer.open(subject);
    await settleAll();
    f.composer.setText("text");
    f.composer.post();
    await settleAll();
    f.composer.closed();
    gate.resolve(answer("142", kind, "A title", "What to do.", kind === "needsConfirmation" ? { question: "repost" } : {}));
    await settleAll();
    expect(f.record.said).toEqual([kind === "unclear" ? "A title. What to do. “Show the open changes” has this change." : "A title. What to do."]);
    expect(posts(f.stand).length).toBe(1);
  }
});
