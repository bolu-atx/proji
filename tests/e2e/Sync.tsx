// A test-only app for the sync end-to-end tests (scripts/e2e/run.sh). It must never ship.
//
// It calls the real `jira` module (`Library.open()`) and draws what Rust returns. It has no data
// logic: every count, text and code comes from Rust. A row of text for each saved issue lets a
// test read the saved data. A test presses "Sync now" to start another sync, or "Start syncing" to turn on the schedule (the
// launch sync is a delta if a recent full sync was saved).

import { host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import {
  Library,
  type BoardRaw,
  type BoardsRead,
  type IssuesRead,
  type Session,
  type SyncStatus,
} from "jira";

// The boards that this test app reads (fixture jira-boards.json: board 11 of APP; fixture jira-full.json: board
// 31 of TEAM, 32 of LAB). A test picks them with `open`'s `host.params` (`{ boards: [{ id: 31, project: "TEAM" }] }`)
// and presses "Next board" to read the next one. The lines below only join what Rust returned: they sort, count
// and decide nothing.
type BoardChoice = { id: number; project: string };
/** The boards that a test named in `host.params.boards`; board 11 of APP when it names none. */
function boardChoices(value: unknown): BoardChoice[] {
  const listed: unknown[] = Array.isArray(value) ? value : [];
  const found = listed.flatMap((one): BoardChoice[] => {
    if (typeof one !== "object" || one === null) return [];
    const entry = one as Record<string, unknown>;
    const id = Number(entry["id"]);
    return Number.isInteger(id) ? [{ id, project: String(entry["project"] ?? "") }] : [];
  });
  return found.length > 0 ? found : [{ id: 11, project: "APP" }];
}
const choices = boardChoices(host.params["boards"]);

function boardLists(board: BoardRaw | null): string {
  if (!board) return "";
  return board.lists
    .map((list) => `${list.sprintId ?? "backlog"}=[${list.members.map((m) => m.issueId).join(",")}]`)
    .join(" ");
}

function boardEstimates(board: BoardRaw | null): string {
  if (!board) return "";
  return board.lists
    .flatMap((list) => list.members)
    .map((m) => `${m.issueId}:${m.estimateState}:${m.estimate ?? "-"}`)
    .join(" ");
}

function Screen() {
  const status = signal<SyncStatus | null>(null);
  const data = signal<IssuesRead | null>(null);
  const failure = signal<string | null>(null);
  const changes = signal(0);
  const starts = signal(0);
  const outcome = signal("Start: none");
  const scheduled = signal("Schedule: none");
  const boards = signal<BoardsRead | null>(null);
  const board = signal<BoardRaw | null>(null);
  const boardNote = signal("Board request: none");
  let loading = 0; // only the newest board read shows: an older answer never replaces it
  const at = signal(0);
  /** The board that the lines below read now. */
  const choice = () => choices[Math.min(at(), choices.length - 1)]!;
  const boardId = () => choice().id;
  let session: Session | null = null;

  async function reload() {
    if (!session) return;
    try {
      data.set(await session.readIssues());
    } catch (error) {
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  async function loadBoards() {
    if (!session) return;
    const mine = ++loading;
    const project = choice().project;
    const id = boardId();
    try {
      const lists = await session.listBoards(project);
      const current = await session.readBoard(id);
      if (mine !== loading) return;
      boards.set(lists);
      board.set(current);
    } catch (error) {
      if (mine !== loading) return;
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  async function wantBoard() {
    if (!session) return;
    try {
      const result = await session.setBoardWanted(boardId(), true);
      boardNote.set(`Board request: want ${result.outcome}`);
      await loadBoards();
    } catch (error) {
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  async function refreshBoard() {
    if (!session) return;
    try {
      const result = await session.refreshBoard(boardId());
      boardNote.set(`Board request: refresh ${result.outcome}`);
    } catch (error) {
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  /** Reads the next board of `choices` (a test-only control; board 11 is the only one by default). */
  async function nextBoard() {
    if (at() + 1 >= choices.length) return;
    at.set(at() + 1);
    board.set(null);
    boardNote.set("Board request: next board");
    await loadBoards();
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
        void loadBoards();
      });
      session.onStatus((next) => {
        status.set(next);
        void loadBoards();
      });
      status.set(await session.status());
      await reload();
      await loadBoards();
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
      <Text class="text-xs text-foreground">
        {`Board list: ${boards()?.listState ?? "none"} ${boards()?.boards.map((b) => `${b.id}:${b.kind}:${b.state}`).join(",") ?? ""}`}
      </Text>
      <Text class="text-xs text-foreground">{boardNote()}</Text>
      <Text class="text-xs text-foreground">
        {`Board ${boardId()}: ${board()?.board?.state ?? "none"} wanted=${board()?.board?.wanted ?? "-"} synced=${board()?.board?.syncedAt ?? "-"} problem=${board()?.board?.problem ?? "-"}`}
      </Text>
      <Text class="text-xs text-foreground">{`Board ${boardId()} lists: ${boardLists(board())}`}</Text>
      <Text class="text-xs text-foreground">{`Board ${boardId()} estimates: ${boardEstimates(board())}`}</Text>
      <Text class="text-xs text-foreground">
        {`Board ${boardId()} issues: ${board()?.issues.map((i) => `${i.id}:${i.source}`).join(" ") ?? ""}`}
      </Text>
      <Text class="text-xs text-foreground">
        {`Board ${boardId()} sprints: ${board()?.sprints.map((x) => `${x.id}:${x.state}`).join(" ") ?? ""} more=${board()?.closedMore ?? "-"}`}
      </Text>
      <View class="flex-row flex-wrap gap-2">
        <Button
          testID="want-board"
          onPress={() => void wantBoard()}
          class="rounded-md border border-input bg-secondary px-3 py-1.5 focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Text class="text-xs font-medium text-secondary-foreground">Want board</Text>
        </Button>
        <Button
          testID="next-board"
          onPress={() => void nextBoard()}
          class="rounded-md border border-input bg-secondary px-3 py-1.5 focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Text class="text-xs font-medium text-secondary-foreground">Next board</Text>
        </Button>
        <Button
          testID="refresh-board"
          onPress={() => void refreshBoard()}
          class="rounded-md border border-input bg-secondary px-3 py-1.5 focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Text class="text-xs font-medium text-secondary-foreground">Refresh board</Text>
        </Button>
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
