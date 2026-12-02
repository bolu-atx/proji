// What Planning and Sprint tests ask of the app-side stand-in (`src/issues/bridge-app.ts`), as plain
// data: the made-up board world, a gate for board reads, and named answers for the change calls. Test
// support only: `App.tsx` never imports it. No function and no code crosses the bridge: a test names
// a builder, and the app side runs it.

import type { ChangeInfo, ChangesAvailable, IssueMoveRequest, QuitQuestion, WriteAnswer } from "jira";

import type { BoardsStandInOptions, BoardWorld } from "./stand-in";

/** The plain data of the board stand-in: the made-up world, and a refusal of `setBoardWanted`. */
export interface BoardsData {
  world?: BoardWorld;
  refuse?: BoardsStandInOptions["refuse"];
}

/** The plain data of the change stand-in that must exist before the first render. */
export interface ChangesData {
  available?: ChangesAvailable;
  /** What `quitQuestion` answers. */
  quit?: QuitQuestion;
}

/** The commands of the board stand-in. */
export type BoardsOp =
  /** The saved data changed: a new revision, and listeners hear a change with no issue. */
  | { op: "boardsBump" }
  /** While `hold` is true, each board read waits for `boardsRelease`. While `fail` is true, each read rejects. */
  | { op: "boardsGate"; hold?: boolean; fail?: boolean }
  /** Lets the held board read at `index` (oldest first) go on, or every held read when there is no index. */
  | { op: "boardsRelease"; index?: number; /** In the same step, answers the oldest held call of this change target. */ answering?: { target: "moveIssues" | "changeStatus" | "columnMoves"; value: unknown } }
  /** The made-up board changed: a sprint (by its ID) or the backlog now holds these issues. The next read shows it; `boardsBump` makes one. */
  | { op: "boardsIssues"; place: number | "backlog"; issues: string[] }
  /** Replaces the open changes that `readChanges` answers with. */
  | { op: "openChanges"; changes: ChangeInfo[] };

/** The answers that the app side builds from the arguments of the call (the issue IDs, for one). */
export type AnswerName = "unclearMove" | "doneMove" | "columnChanges" | "closeQuestion";

const moveAnswer = (request: IssueMoveRequest, outcome: "unclear" | "done") => {
  const unclear = outcome === "unclear";
  const title = unclear ? "Not known whether the issues moved" : "Issues moved";
  return {
    outcome,
    localId: `move-${request.issues[0]}`,
    summary: title,
    title,
    whatToDo: unclear ? "The request may have reached Jira. Check the board. proji will not send it again." : "Every issue is where you sent it.",
    screenName: title,
    issues: request.issues.map((issueId) => ({
      issueId,
      kind: unclear ? ("unclear" as const) : ("done" as const),
      title: unclear ? "May have moved" : "Moved",
      whatToDo: unclear ? "Check the board." : "The issue is where you sent it.",
      screenName: unclear ? "May have moved" : "Issue moved",
    })),
    laterNotSent: false,
    requestsSent: 1,
    unavailable: false,
  };
};

const row = (id: string, name: string, toId: string, toName: string, toCategory: string) => ({ id, name, toId, toName, toCategory, canChoose: true, openInJira: false, reason: null });

/** The answer that `name` builds for a call with `args`. */
export function buildAnswer(name: AnswerName, args: unknown[]): unknown {
  switch (name) {
    case "unclearMove":
      return moveAnswer(args[0] as IssueMoveRequest, "unclear");
    case "doneMove":
      return moveAnswer(args[0] as IssueMoveRequest, "done");
    case "columnChanges":
      return { issueId: args[0] as string, list: 7, currentStatusId: "1", text: null, changes: [row("21", "Start progress", "2", "Doing", "indeterminate"), row("31", "Done", "3", "Done", "done")] };
    case "closeQuestion": {
      // As Rust answers: without the person's yes the first call only asks (`changes-state.ts:190`); with it, the change closes.
      const accepted = args[1] === true;
      const answer: WriteAnswer = {
        kind: accepted ? "closed" : "needsConfirmation",
        question: accepted ? null : "close",
        issueId: "",
        title: accepted ? "Closed" : "Close without checking?",
        whatToDo: accepted ? "The result was never known." : "Jira may have made this change.",
        screenName: accepted ? "Closed" : "Close?",
        unavailable: false,
        localId: null,
      };
      return answer;
    }
  }
}

/** The gate of board reads (`BoardsStandInOptions.hold` and `fail`), driven by `boardsGate` and `boardsRelease`. */
export function createBoardsGate() {
  const state = { hold: false, fail: false };
  const waits: (() => void)[] = [];
  return {
    options: {
      hold: (): Promise<void> | null => (state.hold ? new Promise<void>((resolve) => waits.push(resolve)) : null),
      fail: () => state.fail,
    },
    set(op: Extract<BoardsOp, { op: "boardsGate" }>) {
      if (op.hold !== undefined) state.hold = op.hold;
      if (op.fail !== undefined) state.fail = op.fail;
    },
    release(index?: number) {
      if (index === undefined) {
        for (const resolve of waits.splice(0)) resolve();
        return;
      }
      const one = waits.splice(index, 1)[0];
      if (one === undefined) throw new Error(`No held board read ${index} to release.`);
      one();
    },
  };
}

export type BoardsGate = ReturnType<typeof createBoardsGate>;
