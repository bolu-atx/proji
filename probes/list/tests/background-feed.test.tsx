import { expect, open, test, type App } from "nsh/test";
import { WINDOW } from "./driver";

async function start(status = false) {
  const app = await open("./background/Session.tsx", WINDOW);
  await app.waitFor("text:/^ready r1 /");
  if (status) await app.press("id:status-layout");
  return app;
}
/** The issue rows on screen, from the top, with their boxes. The first can be partly visible. */
function visible(app: App) {
  const names: string[] = [];
  const walk = (node: NonNullable<ReturnType<App["accessibility"]>>) => {
    if (node.role === "treeitem" && node.name.includes("APP-")) names.push(node.name);
    node.children.forEach(walk);
  };
  const root = app.accessibility("id:list"); if (root) walk(root);
  const top = app.layout("id:list")!.y;
  const rows = names.map((id) => ({ id, box: app.layout(`label:${id}`) })).filter(({ box }) => box && !box.hidden && box.y + box.height > top).sort((a, b) => a.box!.y - b.box!.y);
  if (rows.length < 2) throw new Error("no visible rows");
  return rows;
}
/** The key, such as APP-100, that starts a row's accessible name. */
function keyOf(name: string) { return /^(APP-\d+)/.exec(name)![1]; }
function diagnostic(app: App) { return app.texts().find((s) => s.includes(" reads") && s.includes(" listeners")) ?? ""; }
async function press(app: App, id: string, result: string) {
  await app.press(`id:${id}`); await app.waitFor(`text:/${result}/`);
  // A failed step shows "ERROR <step>: ...", which can also match the result pattern.
  expect(diagnostic(app)).not.toMatch(/^ERROR/);
}

for (const status of [false, true]) {
  test(`${status ? "status" : "tree"}: background changes above preserve a partially visible issue and pixel offset`, async () => {
    const app = await start(status);
    await app.scroll("id:list", 1477);
    const [first] = visible(app);
    await press(app,"apply-above","r2 reads");
    expect(app.layout(`label:${first.id}`)?.y).toBe(first.box?.y);
  });

  test(`${status ? "status" : "tree"}: the first visible issue keeps its place when it moves to the top`, async () => {
    const app = await start(status);
    await app.scroll("id:list", 1477);
    const [first] = visible(app);
    await app.type("id:target", keyOf(first.id));
    await press(app, "apply-target-move", "r2 reads");
    expect(app.layout(`label:${first.id}`)?.y).toBe(first.box?.y);
  });

  // In the status layout this checks the List's own anchoring: it passes without the probe's scroll
  // command. In the tree layout the List drops its anchor and the probe's command is needed.
  test(`${status ? "status (List's own anchoring)" : "tree"}: when the first visible issue is removed the next row below keeps its place`, async () => {
    const app = await start(status);
    await app.scroll("id:list", 1477);
    const [first, second] = visible(app);
    await app.type("id:target", keyOf(first.id));
    await press(app, "apply-target-remove", "r2 reads");
    expect(app.layout(`label:${second.id}`)?.y).toBe(second.box?.y);
  });

  test(`${status ? "status" : "tree"}: updates preserve text, focus, selection and closed rows`, async () => {
    const app=await start(status);
    await app.type("id:input","unchanged draft");
    const before=diagnostic(app);
    // A keyboard shortcut is not used to drive a batch: keep input focus while the real
    // worker is driven via a test-only button whose press does not request focus.
    await press(app,"apply-title","r2 reads");
    expect(diagnostic(app)).toContain("textunchanged draft");
    expect(diagnostic(app)).toContain("focustrue");
    const selection=/ id([^ ]+)/.exec(before)?.[1];
    expect(diagnostic(app)).toContain(`id${selection}`);
  });
}

test("events during a read cause one more read, and a held late result after stop is dropped",async()=>{
  const app=await start();
  await press(app,"hold","read held");
  await press(app,"apply-title","saved title");
  await press(app,"release","r2 reads3");
  await press(app,"hold","read held");
  await press(app,"apply-title","saved title");
  await press(app,"stop","stopped r2");
  await press(app,"folder","folder deleted");
});

test("waiting committed events are combined into one notification",async()=>{
  const app=await start();
  await press(app,"combine","r5 reads");
  expect(diagnostic(app)).toContain("events1/4");
});

test("a failed read keeps old rows and the next event retries; stop and start uses a new store",async()=>{
  const app=await start();
  await press(app,"fail","will fail");
  await press(app,"apply-title","error.*injected read failure");
  expect(diagnostic(app)).toContain("r1 reads2");
  expect(app.texts()).not.toContain("Background title 1");
  await press(app,"apply-title","r3 reads3");
  expect(app.texts()).toContain("Background title 2");
  await press(app,"stop","stopped");
  await press(app,"folder","folder deleted");
  await press(app,"restart","restarted r1");
  expect(diagnostic(app)).toContain("listeners1");
});

for (const status of [false,true]) {
  test(`${status ? "status" : "tree"}: removing the selection picks the next visible surviving issue`, async () => {
    const app=await start(status);
    await press(app,"apply-selection","r2 reads");
    const d=diagnostic(app);
    const id=/ id([^ ]+)/.exec(d)?.[1];
    const next=/ next([^ ]+)/.exec(d)?.[1];
    expect(id).toBe(next);
    expect(d).not.toContain("id10000 ");
  });
}

test("a status move into a closed group keeps a hidden selection; the next move selects the first visible row",async()=>{
  const app=await start(true);
  await app.press("id:closed");
  await app.press("id:select-root");
  await press(app,"apply-hide","r2 reads");
  expect(diagnostic(app)).toContain("id10000 ");
  expect(app.layout("id:row-10000")).toBeNull();
  await app.keyboard.press("j");
  expect(diagnostic(app)).toContain("idstatus:To Do ");
});

test("closing and reopening the window joins the old worker and leaves only the new listener",async()=>{
  const app=await start();
  await app.window("main").pressClose();
  await app.reopen();
  await app.waitFor("text:/ready r1 .*reopened-clean/");
  expect(diagnostic(app)).toContain("listeners1");
  await press(app,"apply-title","r2 reads");
  expect(diagnostic(app)).toContain("events1/1");
});

for (const status of [false, true]) {
  test(`${status ? "status" : "tree"}: an update keeps unchanged issue objects and closed rows closed`, async () => {
    const app = await start(status);
    await app.press("id:closed");
    expect(diagnostic(app)).toContain("closedRoottrue");
    await press(app, "apply-title", "saved title r2 reads");
    expect(diagnostic(app)).toContain("identitytrue");
    expect(diagnostic(app)).toContain("closedRoottrue");
    expect(diagnostic(app)).toContain("closedDonetrue");
  });

  test(`${status ? "status" : "tree"}: a moved subtree keeps its children, the selection and the open state`, async () => {
    const app = await start(status);
    await press(app, "apply-move", "r2 reads");
    const d = diagnostic(app);
    const moved = /moved(\d+)/.exec(d)?.[1];
    expect(moved).toBeDefined();
    expect(d).toContain(`id${moved} `);
    expect(d).toMatch(/from\d+ nowundefined kidstrue/);
  });
}

test("a commit made before the listener exists is in the first read", async () => {
  const app = await start();
  await press(app, "presub", "presub r2 reads2 events0.0");
});

test("a request() made at the very end of a read loop starts another read", async () => {
  const app = await start();
  await press(app, "race", "raced r2 reads3");
});

test("background updates never call reveal()", async () => {
  const app = await start();
  for (const step of ["title", "above", "selection", "hide"]) {
    await press(app, `apply-${step}`, `saved ${step}`);
    await app.waitFor("text:/ r\\d+ reads/");
  }
  await app.press("id:stop");
  expect(diagnostic(app)).toContain("reveals0");
});

test("a failed save shows its error, changes nothing, and the next save clears it but not a read error", async () => {
  const app = await start();
  await press(app, "fail-write", "failed write r1 ");
  expect(diagnostic(app)).toContain("saveerrinjected rollback");
  await press(app, "fail", "will fail");
  await press(app, "step", "stepped");
  await app.waitFor("text:/errorError: injected read failure/");
  expect(diagnostic(app)).toContain("saveerr corrections");
  await press(app, "step", "stepped r3 ");
  expect(diagnostic(app)).toContain("saveerr corrections");
});

test("Update 100 after a removal does not bring the removed issue back", async () => {
  const app = await start();
  await press(app, "remove-then-update", "saved removal-update r3 ");
  expect(diagnostic(app)).toContain("removedbackfalse");
});

for (const status of [false, true]) {
  test(`${status ? "status" : "tree"}: a background change that moves nothing above the kept row sends no scroll command`, async () => {
    const app = await start(status);
    await app.scroll("id:list", 1477);
    await press(app, "apply-title", "r2 reads");
    await app.waitFor("text:/ corrections0 /");
    await press(app, "apply-above", "r3 reads");
    expect(diagnostic(app)).toContain("corrections0 skipped0");
  });
}

test("tree: a row closed during the wait sends no scroll command and the view keeps its place", async () => {
  const app = await start(false);
  await app.scroll("id:list", 1477);
  const [first] = visible(app);
  await app.type("id:target", keyOf(first.id));
  await press(app, "gate-on", "gate on");
  await app.press("id:apply-target-move");
  await app.press("id:close-early");
  // The kept row moved to the top of its siblings, so check the row below it.
  const [, second] = visible(app);
  const closed = second.box?.y;
  await press(app, "gate-off", "gate off");
  await app.waitFor("text:/ r2 reads/");
  expect(app.layout(`label:${second.id}`)?.y).toBe(closed);
  // The rows changed during the wait, so the update sent no scroll command of its own.
  expect(diagnostic(app)).toContain("corrections0");
});

test("a user scroll during the wait is not undone", async () => {
  const app = await start(false);
  await app.scroll("id:list", 1477);
  const [first] = visible(app);
  await app.type("id:target", keyOf(first.id));
  await press(app, "gate-on", "gate on");
  await app.press("id:apply-target-move");
  await app.scroll("id:list", 400);
  const [now] = visible(app);
  await press(app, "gate-off", "gate off");
  await app.waitFor("text:/ r2 reads/");
  expect(app.layout(`label:${now.id}`)?.y).toBe(now.box?.y);
  expect(diagnostic(app)).toContain("corrections0 skipped1");
});

test("a failed save followed by a good one in one combined delivery is still counted and shown", async () => {
  const app = await start();
  await press(app, "combine-fail", "combined failure r2 ");
  const d = diagnostic(app);
  expect(d).toContain("saveerr corrections");
  expect(d).toContain("failures1 lastfailinjected rollback");
  expect(d).toContain("events1/2");
});

test("the soak's final check passes after a good run of single batches", async () => {
  const app = await start();
  for (const n of [2, 3, 4]) await press(app, "step", `stepped r${n} `);
  await press(app, "check", "check ok");
});

test("the soak's final check fails when the last event is dropped", async () => {
  const app = await start();
  await press(app, "step", "stepped r2 ");
  await press(app, "drop-next", "dropping");
  await app.press("id:step");
  await app.press("id:check");
  await app.waitFor("text:/ERROR check ok: .*TSX shows revision 2, the database is at 3; the last event was for revision 2/");
});

test("the soak's final check fails when an error happened and cleared", async () => {
  const app = await start();
  await press(app, "fail-write", "failed write r1 ");
  await press(app, "step", "stepped r2 ");
  await app.waitFor("text:/ saveerr corrections/");
  await app.press("id:check");
  await app.waitFor("text:/ERROR check ok: .*1 failed save\\(s\\) happened/");
});

test("the soak's final check fails when a read error happened and cleared", async () => {
  const app = await start();
  await press(app, "fail", "will fail");
  await press(app, "step", "stepped");
  await app.waitFor("text:/errorError: injected read failure/");
  await press(app, "step", "stepped r3 ");
  await app.waitFor("text:/ error saveerr/");
  await app.press("id:check");
  await app.waitFor("text:/ERROR check ok: .*1 read error\\(s\\) happened/");
});

test("the soak's final check fails when an issue differs", async () => {
  const app = await start();
  await press(app, "step", "stepped r2 ");
  await press(app, "corrupt", "corrupted");
  await app.press("id:check");
  await app.waitFor("text:/ERROR check ok: .*TSX issues differ from the database/");
});

test("a user scroll while the update waits for its second measurement is not undone", async () => {
  const app = await start(false);
  await app.scroll("id:list", 1477);
  const [first] = visible(app);
  await app.type("id:target", keyOf(first.id));
  await press(app, "gate2-on", "gate2 on");
  await app.press("id:apply-target-move");
  await app.waitFor("text:/ gate2w1 /");
  // The rows are published and the anchor waits. The user scrolls the list now.
  await app.scroll("id:list", 400);
  const [now] = visible(app);
  await press(app, "gate2-off", "gate2 off");
  await app.waitFor("text:/ r2 reads/");
  expect(app.layout(`label:${now.id}`)?.y).toBe(now.box?.y);
  expect(diagnostic(app)).toContain("corrections0 skipped1");
});

test("the backend measurement keeps one normal sample for each run", async () => {
  const app = await start();
  await press(app, "backend", "backend r1 ");
  expect(diagnostic(app)).toContain("samplessave3 prepare3 post3 combined3");
});
