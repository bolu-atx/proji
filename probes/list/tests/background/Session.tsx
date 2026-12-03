// Deterministic integration surface: real Rust worker/store, shared reader and List, no timers.
import { cleanup, effect, mount, signal, Text, untracked, View, type InputRef } from "nsh";
import { Button, Input } from "nsh/base";
import { Window, Application, currentWindow } from "nsh/desktop";
import { Background, Fixture, type StoredIssue } from "list-native";
import { Session, backgroundError, combinedEvents, notifications, readsStarted, saveError, saveFailures, lastSaveError, shownRevision, updateSession100 } from "../../src/background";
import { finalCheck } from "../../src/perf/soak-check";
import { backend } from "../../src/perf/background-run";
import { anchorCorrections, anchorSkipped, anchorWaiting, setAnchorGate, setAnchorGate2 } from "../../src/anchor";
import { revealCount } from "../../src/reveal";
import { expanded, closedGroups, tree, issues, items, layout, load, selectedId, SEED } from "../../src/state";
import { RowList } from "../../src/views/RowList";
import { bindKeys } from "../../src/keybindings";
import { close, select } from "../../src/actions";

let shutdown = Promise.resolve();
let previousPath = "";
let reopened = "first";

export function TestSession() {
  let session: Session;
  let input: InputRef | undefined;
  const done = signal("loading");
  const text = signal("");
  const focus = signal(false);
  const selectedBefore = signal("");
  const nextAfterRemoval = signal("");
  const unchanged = signal(false);
  const range = signal("0:0");
  const target = signal("");
  const samples = signal("");
  const moved = signal("");
  const removedId = signal("");
  const movedFrom = signal("");
  const kids = signal<string[]>([]);
  let lastPath = "";
  let round = 0;
  let held = false;
  let gate: Promise<void> = Promise.resolve();
  let openGate: () => void = () => {};
  let gate2: Promise<void> = Promise.resolve();
  let openGate2: () => void = () => {};
  let updateRound = 100;
  let database: StoredIssue[] = [];
  // Module signals outlive a window in the headless runner, so start each window in the tree layout.
  untracked(() => { layout.set("tree"); revealCount(true); anchorCorrections.set(0); anchorSkipped.set(0); saveError.set(""); setAnchorGate(null); setAnchorGate2(null); anchorWaiting.set(0); load(); shownRevision.set(0); readsStarted.set(0); notifications.set(0); combinedEvents.set(0); });
  bindKeys();
  const run = (name: string, work: () => Promise<void>) => {
    void work().then(() => done.set(name), (error) => done.set(`ERROR ${name}: ${String(error)}`));
  };
  const start = async () => { session = new Session(); await session.start(0); lastPath = session.feed!.path; database = (await session.feed!.list()).issues; };
  run("ready", start);
  const window = currentWindow();
  const stop = () => { previousPath=lastPath; shutdown=session?.stop() ?? Promise.resolve(); void shutdown.catch((e) => console.error(e)); };
  cleanup(stop);
  let wasOpen = false;
  effect(() => {
    if (window.state() !== null) wasOpen = true;
    else if (wasOpen) stop();
  });
  const apply = async (name: string) => {
    const feed = session.feed!;
    const rows = database;
    const save = async (changed: StoredIssue[], removed: string[]) => {
      await feed.apply(changed, removed);
      const edits=new Map(changed.map((r)=>[r.issue.id,r]));
      database=database.filter((r)=>!removed.includes(r.issue.id)).map((r)=>edits.get(r.issue.id)??r);
    };
    selectedBefore.set(selectedId() ?? "");
    const prior=issues().find((r)=>r.id!==rows[0].issue.id);
    if (name === "title") {
      const row = rows[0];
      await save([{ ...row, issue: { ...row.issue, title: `Background title ${++round}` } }], []);
      // A held read cannot settle; its test releases it and checks the result itself.
      if (!held) await session.settled();
      unchanged.set(issues().find((r)=>r.id===prior?.id)===prior);
    } else if (name === "target-move" || name === "target-remove") {
      // The test names the first visible issue by key. It moves to the top, or goes away.
      const row = rows.find((r) => r.issue.key === target())!;
      if (name === "target-move") await save([{ ...row, position: -1_000_000 }], []);
      else await save([], [row.issue.id]);
    } else if (name === "above") {
      await save([], [rows[0].issue.id]);
    } else if (name === "selection") {
      const at=items().findIndex((r)=>r.id===selectedId());
      nextAfterRemoval.set(items()[at+1]?.id ?? items()[at-1]?.id ?? "");
      await save([], [selectedId()!]);
    } else if (name === "move") {
      // A subtree moves with its root: take an issue that has both a parent and children.
      const row = rows.find((r) => r.issue.parentId && rows.some((c) => c.issue.parentId === r.issue.id))!;
      select(row.issue.id);
      moved.set(row.issue.id);
      movedFrom.set(row.issue.parentId ?? "");
      kids.set(rows.filter((c) => c.issue.parentId === row.issue.id).map((c) => c.issue.id));
      await save([{ ...row, issue: { ...row.issue, parentId: null, level: 0 }, position: 4000.5 }], []);
    } else if (name === "hide") {
      const row = rows.find((r) => r.issue.id === selectedId())!;
      await save([{ ...row, issue: { ...row.issue, status: "Done", statusCategory: "done" } }], []);
    }
  };
  return <View class="flex-1 bg-background">
    {/* A press on these buttons must not end the text field's editing. */}
    <View class="flex-row flex-wrap gap-1" focusable={false}>
      <Each of={["title", "above", "selection", "move", "hide", "target-move", "target-remove"]}>
        {(name) => <Button testID={`apply-${name()}`} onPress={() => run(`saved ${name()}`, () => apply(name()))}><Text>{name()}</Text></Button>}
      </Each>
      <Button testID="hold" onPress={() => run("read held", async () => {
        held = true; session.feed!.holdRead(); void session.request(); await session.feed!.readEntered();
      })}><Text>Hold read</Text></Button>
      <Button testID="release" onPress={() => run("released", async () => { held = false; session.feed!.releaseRead(); await session.settled(); })}><Text>Release read</Text></Button>
      <Button testID="fail" onPress={() => { session.feed!.failRead(); done.set("will fail"); }}><Text>Fail next read</Text></Button>
      <Button testID="combine" onPress={() => run("combined", async () => {
        session.feed!.holdEvents();
        for (let n = 0; n < 4; n++) await apply("title");
        session.feed!.releaseEvents();
      })}><Text>Combine events</Text></Button>
      <Button testID="stop" onPress={() => run("stopped", async () => { held = false; await session.stop(); await session.settled(); })}><Text>Stop</Text></Button>
      <Button testID="restart" onPress={() => run("restarted", async () => {
        await session.stop(); shownRevision.set(0); await start();
      })}><Text>Restart</Text></Button>
      <Button testID="gate-on" onPress={() => run("gate on", async () => {
        held = true; gate = new Promise<void>((resolve) => { openGate = resolve; }); setAnchorGate(() => gate);
      })}><Text>Hold anchor</Text></Button>
      <Button testID="gate-off" onPress={() => run("gate off", async () => {
        held = false; openGate(); await session.settled(); setAnchorGate(null);
      })}><Text>Release anchor</Text></Button>
      <Button testID="gate2-on" onPress={() => run("gate2 on", async () => {
        held = true; gate2 = new Promise<void>((resolve) => { openGate2 = resolve; }); setAnchorGate2(() => gate2);
      })}><Text>Hold second measure</Text></Button>
      <Button testID="gate2-off" onPress={() => run("gate2 off", async () => {
        held = false; openGate2(); await session.settled(); setAnchorGate2(null);
      })}><Text>Release second measure</Text></Button>
      <Button testID="combine-fail" onPress={() => run("combined failure", async () => {
        // A failed save, then a good one, delivered as one combined event.
        session.feed!.holdEvents();
        session.feed!.failWrite();
        await session.feed!.step().then(() => { throw new Error("the save should fail"); }, () => {});
        await session.feed!.step();
        session.feed!.releaseEvents();
      })}><Text>Fail then save, combined</Text></Button>
      <Button testID="backend" onPress={() => run("backend", async () => {
        const result = await backend(3);
        samples.set(`save${result.saveTransaction.n} prepare${result.prepareBatch.n} post${result.commitToPost.n} combined${result.combinedEvents.length}`);
      })}><Text>Backend samples</Text></Button>
      <Button testID="check" onPress={() => run("check ok", async () => { await finalCheck(session, 300); })}><Text>Final check</Text></Button>
      <Button testID="drop-next" onPress={() => run("dropping", async () => { session.drop = () => { session.drop = null; return true; }; })}><Text>Drop next event</Text></Button>
      <Button testID="corrupt" onPress={() => run("corrupted", async () => { issues.set(issues().slice(1)); })}><Text>Change an issue</Text></Button>
      <Button testID="close-early" onPress={() => {
        // What a user does while the update waits: close a small open parent near the top. This is
        // not the `close` action, which would also reveal the selection.
        const row = items().slice(2, 25).find((it) => it.kind === "issue" && it.children.length > 0 && it.children.length <= 5 && expanded().has(it.id));
        if (!row) throw new Error("no small parent near the top");
        expanded.set(new Set([...expanded()].filter((id) => id !== row.id)));
        done.set("closed early");
      }}><Text>Close early</Text></Button>
      <Button testID="update" onPress={() => run("saved update", async () => { held = false; await updateSession100(session, ++updateRound); })}><Text>Update 100</Text></Button>
      <Button testID="remove-then-update" onPress={() => run("saved removal-update", async () => {
        const id = Fixture.updates(SEED, 1)[0].id;
        await session.feed!.apply([], [id]);
        removedId.set(id);
        await updateSession100(session, 1);
      })}><Text>Remove then update</Text></Button>
      <Button testID="fail-write" onPress={() => run("failed write", async () => {
        session.feed!.failWrite();
        await session.feed!.step().then(() => { throw new Error("the save should fail"); }, () => {});
      })}><Text>Fail next save</Text></Button>
      <Button testID="step" onPress={() => run("stepped", async () => { await session.feed!.step(); })}><Text>Step</Text></Button>
      <Button testID="race" onPress={() => run("raced", async () => {
        // A request() made at the end of the read loop must start another read.
        session.idle = () => { session.idle = null; void session.request(); };
        await apply("title");
      })}><Text>Request at the end</Text></Button>
      <Button testID="presub" onPress={() => run("presub", async () => {
        await session.stop(); shownRevision.set(0); session = new Session();
        await session.start(0, 100, (feed) => feed.step()); lastPath = session.feed!.path;
      })}><Text>Commit before subscribing</Text></Button>
      <Button testID="folder" onPress={() => run("folder deleted", async () => {
        if (await Background.folderExists(lastPath)) throw new Error("folder remains");
        if (Background.listeners() !== 0) throw new Error("listener remains");
      })}><Text>Check folder</Text></Button>
      <Button testID="status-layout" onPress={() => layout.set("status")}><Text>Status</Text></Button>
      <Button testID="closed" onPress={() => {close("status:Done"); close("10000");}}><Text>Close</Text></Button>
      <Button testID="select-root" onPress={() => select("10000")}><Text>Select root</Text></Button>
      <Button testID="select-child" onPress={() => select("10001")}><Text>Select child</Text></Button>
      <Button testID="range" onPress={() => {input?.focus(); input?.setSelection(2, 5);}}><Text>Select text</Text></Button>
    </View>
    <Input ref={input} testID="input" accessibilityLabel="Draft" class="h-7 border border-input text-foreground"
      value={text()} onChange={({value}) => text.set(value)} onFocus={() => focus.set(true)} onBlur={() => focus.set(false)}
      onSelectionChange={({start,end}) => range.set(`${start}:${end}`)} />
    <Input testID="target" accessibilityLabel="Target key" class="h-7 border border-input text-foreground" value={target()} onChange={({value}) => target.set(value)} />
    <Text testID="diagnostics" class="text-xs text-foreground">{`${done()} r${shownRevision()} reads${readsStarted()} events${notifications()}/${combinedEvents()} id${selectedId()} focus${focus()} text${text()} range${range()} rows${items().length} listeners${Background.listeners()} ${reopened} old${selectedBefore()} next${nextAfterRemoval()} identity${unchanged()} closedRoot${!expanded().has("10000")} closedDone${closedGroups().has("Done")} parent${tree().byId.get("10001")?.parent?.id} moved${moved()} from${movedFrom()} now${tree().byId.get(moved())?.parent?.id} kids${kids().every((k) => tree().byId.get(k)?.parent?.id === moved())} error${backgroundError()} saveerr${saveError()} corrections${anchorCorrections()} skipped${anchorSkipped()} reveals${revealCount()} failures${saveFailures()} lastfail${lastSaveError()} gate2w${anchorWaiting()} samples${samples()} removedback${issues().some((r) => r.id === removedId())}`}</Text>
    <View class="flex-1"><RowList layout={layout()} /></View>
  </View>;
}
Application.setQuitMode("explicit");
Application.on("reopen", () => {
  void (async () => {
    await shutdown;
    const clean = Background.listeners() === 0 && !(await Background.folderExists(previousPath));
    reopened = clean ? "reopened-clean" : "REOPEN-LEAK";
    Window.open(TestSession, {id:"main", title:"Background lifecycle"});
  })().catch((e) => console.error(e));
});
mount(() => <Window id="main">{TestSession}</Window>);
