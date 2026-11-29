// Opt-in packaged background measurements and soak. No timing threshold decides correctness.
import { Background, Measurement, type RunConfig } from "list-native";
import { Session, shownRevision } from "../background";
import { anchorCorrections, anchorSkipped, ownCommand } from "../anchor";
import { finalCheck } from "./soak-check";
import { close, move, open, switchLayout } from "../actions";
import { buildTree, flatten, groupByStatus, largestParent, parentIds } from "../model";
import { scrollToOffset } from "../reveal";
import { expanded, issues, layout, load, order, runStatus, tree, treeImpl } from "../state";
import { nextFrame, sleep, timeAction } from "./frames";
import { show } from "./scenarios";
import { summarize } from "./stats";

const LIMITS = {
  bridge: "JS invocation to Promise resolution, including blocking-pool queue, SQLite, conversion and delivery to TSX; excludes rendering and pixels.",
  first: "First list read on a newly seeded session, excluding temporary folder creation and seeding (reported separately).",
  save: "SQLite transaction only, excluding batch preparation, writer queue and delivery to TSX. The held write is excluded.",
  prepare: "Reading the current rows on the writer connection and preparing the batch, before its transaction.",
  event: "Commit to engine-thread post, excluding the later JS callback turn and the list read. Combined counts count committed revisions, not issues.",
  model: "Synchronous TSX tree construction and sibling ordering, then flatten/group, excluding Rust reads, bindings, layout and drawing.",
  actions: "Calls the same handlers as the keys; handler, firstCallback, secondCallback and afterReveal have the story 1.1 limits. No key delivery or pixel timing. Frame waits can exceed visible latency.",
  memory: "ps resident bytes of the current app process, including the engine and native views; not the separate compiler or driver. Samples every ten seconds during soak.",
};

function ensure(ok: boolean, message: string) { if (!ok) throw new Error(message); }
async function timed<T>(out: number[], work: () => Promise<T>): Promise<T> {
  const start = performance.now();
  const value = await work(); out.push(performance.now() - start); return value;
}

/** The store and bridge samples. Exported for a headless test; the packaged run calls it too. */
export async function backend(runs: number) {
  const setup: number[] = [], first: number[] = [], one: number[] = [], idle: number[] = [], saving: number[] = [];
  const saves: number[] = [], prepares: number[] = [], events: number[] = [], combined: number[] = [];
  for (let n = 0; n < runs; n++) {
    const feed = await timed(setup, () => Background.open(1, 100, 0));
    // Each run has its own flag and count. Only the event of the held write is left out.
    let held = false;
    let arrived = 0;
    const waiting: { count: number; resolve: () => void }[] = [];
    // Resolves when this run has had `count` events, by waiting for the event, not for a time.
    const eventsReached = (count: number) => new Promise<void>((resolve) => {
      if (arrived >= count) resolve(); else waiting.push({ count, resolve });
    });
    const stop = feed.onRevision((event) => {
      if (!held) {
        saves.push(event.saveMs); prepares.push(event.prepareMs); events.push(event.milliseconds); combined.push(event.combined);
      }
      arrived++;
      for (const w of waiting.splice(0)) { if (arrived >= w.count) w.resolve(); else waiting.push(w); }
    });
    try {
      const snapshot = await timed(first, () => feed.list());
      await timed(one, () => feed.issue(snapshot.issues[0].issue.id));
      await timed(idle, () => feed.list());
      await feed.step();
      await eventsReached(1);
      // A real open SQLite transaction spans the read, without guessing from elapsed time.
      held = true; feed.holdWrite();
      const save = feed.step();
      try {
        await feed.writeEntered();
        await timed(saving, () => feed.list());
      } finally { feed.releaseWrite(); await save; }
      await eventsReached(2);
      await nextFrame();
    } finally { stop(); await feed.stop(); }
  }
  for (const [name, values] of Object.entries({ save: saves, prepare: prepares, commitToPost: events, combined })) {
    ensure(values.length === runs, `${name} has ${values.length} samples for ${runs} runs`);
  }
  return {
    setup: summarize(setup), firstListToTSX: summarize(first), oneIssueToTSX: summarize(one),
    listWithoutSave: summarize(idle), listDuringOpenWrite: summarize(saving),
    saveTransaction: summarize(saves), prepareBatch: summarize(prepares), commitToPost: summarize(events), combinedEvents: combined,
  };
}

function modelSamples(runs: number) {
  const build: number[] = [], flattenMs: number[] = [], status: number[] = [];
  for (let n = 0; n < runs; n++) {
    let start = performance.now(); const result = buildTree(issues(), order()); build.push(performance.now() - start);
    start = performance.now(); flatten(result.roots, expanded()); flattenMs.push(performance.now() - start);
    start = performance.now(); groupByStatus(issues(), result, order(), new Set()); status.push(performance.now() - start);
  }
  return { buildAndOrderTree: summarize(build), flatten: summarize(flattenMs), groupStatus: summarize(status) };
}

async function actions(runs: number) {
  const results = [];
  for (const updates of [false, true]) {
    load(); shownRevision.set(0);
    const session = updates ? new Session() : null;
    try {
      if (session) await session.start(250);
      for (const view of ["flat-list", "status"] as const) {
        await show(view);
        const parent = largestParent(tree())!.id;
        const series: Record<string, Awaited<ReturnType<typeof timeAction>>[]> = {};
        const sample = async (name: string, action: () => void) => {
          const values = series[name] ??= [];
          values.push(await timeAction(action));
        };
        for (let n = 0; n < runs; n++) {
          await sample("move", () => move(n % 2 ? -1 : 1));
          const id = view === "status" ? "status:To Do" : parent;
          await sample("close", () => close(id));
          await sample("open", () => open(id));
          await sample("switchLayout", switchLayout);
          await sample("switchBack", switchLayout);
          await sample("scroll", () => scrollToOffset(1500 + (n % 2) * 720));
        }
        results.push({updates, view, model: modelSamples(runs), scenarios: Object.fromEntries(Object.entries(series).map(([name, samples]) => [name,
          Object.fromEntries((["handler", "firstCallback", "secondCallback", "afterReveal"] as const).map((key) => [key, summarize(samples.map((s) => s[key]))]))]))});
      }
    } finally { if (session) await session.stop(); }
  }
  return results;
}

async function soak() {
  const options = Measurement.options();
  const memory: {seconds: number; bytes: number}[] = [];
  shownRevision.set(0); load();
  anchorCorrections.set(0); anchorSkipped.set(0);
  const session = new Session();
  const start = performance.now();
  try {
    await session.start(options.interval, options.size);
    const initial = shownRevision();
    let nextMemory = 0, turn = 0;
    while (performance.now() - start < options.seconds * 1000) {
      const elapsed = (performance.now() - start) / 1000;
      if (elapsed >= nextMemory) {
        memory.push({seconds: elapsed, bytes: await Measurement.residentBytes()}); nextMemory += 10;
      }
      move(turn % 2 ? -1 : 1);
      if (turn % 10 === 0) switchLayout();
      scrollToOffset(1200 + (turn % 5) * 180);
      turn++;
      await sleep(Math.min(250, options.interval));
    }
    // The scroll commands of the loop above (`scrollToOffset`, and the reveal of `move`) are marked
    // as the app's own in RowList, so only real input counts as the user's scrolling and the anchor
    // still corrects. The result reports how many corrections it made and skipped.
    // No request() here: the final check waits for the normal events, so a missed update fails it.
    const checked = await finalCheck(session);
    memory.push({seconds: (performance.now() - start) / 1000, bytes: await Measurement.residentBytes()});
    const path = session.feed!.path;
    await session.stop();
    const deleted = !(await Background.folderExists(path));
    const seconds = (performance.now() - start) / 1000;
    const result = {options, seconds, batches: checked.databaseRevision - initial, batchesPerSecond: (checked.databaseRevision - initial) / seconds,
      memory, ...checked, anchorCorrections: anchorCorrections(), anchorSkipped: anchorSkipped(),
      folderDeleted: deleted, listeners: Background.listeners(), events: session.events};
    ensure(deleted && Background.listeners() === 0, `soak cleanup failed: ${JSON.stringify({deleted, listeners: Background.listeners()})}`);
    return result;
  } finally { await session.stop(); }
}

/** Called only for PROJI_PROBE_RUN=background or soak; kept out of gate tests. */
export async function backgroundRun(config: RunConfig) {
  treeImpl.set("flat-list"); layout.set("tree");
  runStatus.set(`running ${config.run}`);
  return {schema: 1, kind: config.run, timing: LIMITS,
    ...(config.run === "soak" ? {soak: await soak()} : {backend: await backend(config.runs), actions: await actions(config.runs)})};
}
