// A test-only app for the sync end-to-end tests (scripts/e2e/run.sh). It must never ship.
//
// It calls the real `jira` module (`Library.open()`) and draws what Rust returns. It has no data
// logic: every count, text and code comes from Rust. A row of text for each saved issue lets a
// test read the saved data. A test presses "Sync now" to start another sync, or "Start syncing" to turn on the schedule (the
// launch sync is a delta if a recent full sync was saved).

import { mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import { Library, type IssuesRead, type Session, type SyncStatus } from "jira";

function Screen() {
  const status = signal<SyncStatus | null>(null);
  const data = signal<IssuesRead | null>(null);
  const failure = signal<string | null>(null);
  const changes = signal(0);
  const starts = signal(0);
  const outcome = signal("Start: none");
  const scheduled = signal("Schedule: none");
  let session: Session | null = null;

  async function reload() {
    if (!session) return;
    try {
      data.set(await session.readIssues());
    } catch (error) {
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  async function start(ifNeeded: boolean) {
    if (!session) return;
    try {
      const result = ifNeeded ? await session.startSyncIfNeeded() : await session.startSync();
      starts.update((n) => n + 1);
      status.set(result.status);
      outcome.set(`Start #${starts()}: ${result.outcome}${result.problem ? ` (${result.problem.code})` : ""}`);
    } catch (error) {
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  async function schedule() {
    if (!session) return;
    try {
      const result = await session.startSyncing();
      scheduled.set(`Schedule: ${result.outcome}`);
      status.set(result.status);
    } catch (error) {
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  async function init() {
    try {
      session = await Library.open();
      session.onChange(() => {
        changes.update((n) => n + 1);
        void reload();
      });
      session.onStatus((next) => status.set(next));
      status.set(await session.status());
      await reload();
      await start(true);
    } catch (error) {
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  void init();

  return (
    <View testID="root" class="flex-1 gap-1 bg-background p-4">
      <Text testID="ready" class="text-sm text-foreground">
        {failure() ?? (status() ? "Ready" : "Opening...")}
      </Text>
      <Text class="text-xs text-foreground">{status()?.summary ?? ""}</Text>
      <Text class="text-xs text-foreground">{`State: ${status()?.state ?? "none"}`}</Text>
      <Text class="text-xs text-foreground">{`Needs sync: ${status()?.needsFullSync ?? "none"}`}</Text>
      <Text class="text-xs text-foreground">{outcome()}</Text>
      <Text class="text-xs text-foreground">{scheduled()}</Text>
      <Text class="text-xs text-foreground">{`Sidebar: ${status()?.sidebarText ?? ""}`}</Text>
      <Text class="text-xs text-foreground">
        {`Busy: ${status()?.busy ?? "none"} Kind: ${status()?.kind ?? "none"} Queued: ${status()?.queued ?? "none"} Paused: ${status()?.paused ?? "none"}`}
      </Text>
      <Text class="text-xs text-foreground">{`Change events: ${changes()}`}</Text>
      <Text class="text-xs text-foreground">{`Revision: ${status()?.revision ?? 0}`}</Text>
      <Text class="text-xs text-foreground">{`Account: ${status()?.accountId ?? "none"}`}</Text>
      <Text class="text-xs text-foreground">
        {status()?.lastSuccess
          ? `Last success: ${status()?.lastSuccess?.startedAt} issues=${status()?.lastSuccess?.issues} context=${status()?.lastSuccess?.contextIssues} projects=${status()?.lastSuccess?.projects}`
          : "Last success: none"}
      </Text>
      <Text class="text-xs text-foreground">
        {status()?.lastFailure
          ? `Last failure: ${status()?.lastFailure?.problem.code}`
          : "Last failure: none"}
      </Text>
      <Text class="text-xs text-foreground">{`Store problem: ${status()?.problem?.code ?? "none"}`}</Text>
      <Text class="text-xs text-foreground">{`Rows: ${data()?.issues.length ?? 0} Links: ${data()?.links.length ?? 0}`}</Text>
      <View class="flex-row flex-wrap gap-2">
        <Button
          testID="sync"
          onPress={() => void start(false)}
          class="rounded-md border border-input bg-secondary px-3 py-1.5 focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Text class="text-xs font-medium text-secondary-foreground">Sync now</Text>
        </Button>
        <Button
          testID="schedule"
          onPress={() => void schedule()}
          class="rounded-md border border-input bg-secondary px-3 py-1.5 focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Text class="text-xs font-medium text-secondary-foreground">Start syncing</Text>
        </Button>
        <Button
          testID="reload"
          onPress={() => void reload()}
          class="rounded-md border border-input bg-secondary px-3 py-1.5 focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Text class="text-xs font-medium text-secondary-foreground">Read again</Text>
        </Button>
      </View>
      <Each of={data()?.links ?? []}>
        {(link) => (
          <Text class="text-xs text-muted-foreground">
            {`Link ${link().id} ${link().typeName} ${link().source.key ?? link().source.id} > ${link().target.key ?? link().target.id} ${link().source.saved ? "saved" : "unsaved"}/${link().target.saved ? "saved" : "unsaved"}`}
          </Text>
        )}
      </Each>
      <Each of={data()?.issues ?? []}>
        {(row) => (
          <Text class="text-xs text-muted-foreground">
            {`Issue ${row().id} ${row().key} p=${row().projectKey ?? "-"} parent=${row().parentId ?? "-"}${row().parentUnavailable ? "!" : ""} ctx=${row().isContext} due=${row().dueDate ?? "-"} start=${row().startDate ?? "-"}@${row().startField ?? "-"} labels=${row().labels.join(",")} who=${row().assigneeAccountId ?? "-"}`}
          </Text>
        )}
      </Each>
    </View>
  );
}

mount(() => <Window id="main">{() => <Screen />}</Window>);
