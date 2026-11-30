// What Planning and Sprint need from a `Session` (stories 7.2 and 7.3). The slow calls are promises (`prepare*`, they run off
// the engine thread). The others answer from Rust's memory at once, so they are not promises (docs/architecture.md).

import type {
  BoardCard,
  BoardChoicesQuery,
  BoardPicker,
  BoardRefresh,
  BoardStepRequest,
  BoardStepResult,
  ChoiceList,
  IssueFacts,
  PlanItem,
  PlanningMove,
  PlanningMoveRequest,
  PlanningQuery,
  PlanningRead,
  SprintQuery,
  SprintRead,
  WantedResult,
} from "jira";

export interface BoardsSession {
  /** The projects, the boards of one project and the boards that are synced now. */
  readBoardPicker(project?: string | null): Promise<BoardPicker>;
  /** Syncs a board, or stops syncing it. At most five boards. */
  setBoardWanted(board: number, wanted: boolean): Promise<WantedResult>;
  /** Reads one board from Jira now. The data comes through the usual change event. */
  refreshBoard(board: number): Promise<BoardRefresh>;
  preparePlanning(query: PlanningQuery): Promise<PlanningRead>;
  planningItem(id: string): PlanItem | null;
  planningStep(request: BoardStepRequest): BoardStepResult;
  planningFacts(issue: string): IssueFacts | null;
  planningChoices(query: BoardChoicesQuery): ChoiceList;
  /** Builds the request that `moveIssues` sends for the selected Planning rows (story 8.4). From memory: never async. */
  planningMove(request: PlanningMoveRequest): PlanningMove;
  prepareSprint(query: SprintQuery): Promise<SprintRead>;
  sprintCard(id: string): BoardCard | null;
  sprintStep(request: BoardStepRequest): BoardStepResult;
  sprintFacts(issue: string): IssueFacts | null;
  sprintChoices(query: BoardChoicesQuery): ChoiceList;
}
