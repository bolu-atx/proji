// Makes `Library.open` wait for every earlier open and close to end. A session's `close()` stops and
// joins its sync worker (`Session.close` in ext/jira/src/library.rs), and the sync holds a file lock on
// the database. A new session that started its sync before the old one ended would find the lock taken
// and fail with "already running". The window closes its session in a `cleanup` and does not wait, so
// this keeps the promises and the next open waits for them.

import type { SessionLike } from "../issues/issues-state";

/** `open` is `() => Library.open()`. The result is the same call, with the wait. Its sessions track their `close()`. */
export function inOrder(open: () => Promise<SessionLike>): () => Promise<SessionLike> {
  const pending = new Set<Promise<void>>();
  /** Keeps `work` in `pending` until it ends, however it ends. The caller still gets `work` itself. */
  function track<T>(work: Promise<T>): Promise<T> {
    const done: Promise<void> = work.then(
      () => {},
      () => {},
    );
    pending.add(done);
    void done.then(() => pending.delete(done)); // runs before any wait on `done`, which was added later
    return work;
  }
  return async () => {
    while (pending.size > 0) await Promise.all([...pending]);
    const session = await track((async () => open())());
    return {
      onChange: (listener) => session.onChange(listener),
      onStatus: (listener) => session.onStatus(listener),
      status: () => session.status(),
      readView: (query) => session.readView(query),
      readChoices: (query) => session.readChoices(query),
      startSyncing: () => session.startSyncing(),
      startSync: () => session.startSync(),
      readDetails: (issueId) => session.readDetails(issueId),
      refreshDetails: (issueId, explicit) => session.refreshDetails(issueId, explicit),
      cancelDetails: () => session.cancelDetails(),
      prepareTimeline: (query) => session.prepareTimeline(query),
      timelineFrame: (request) => session.timelineFrame(request),
      timelineMove: (request) => session.timelineMove(request),
      timelineStep: (request) => session.timelineStep(request),
      timelineDetails: (request) => session.timelineDetails(request),
      relationMap: () => session.relationMap(),
      readRelations: (issueId) => session.readRelations(issueId),
      readBoardPicker: (project) => session.readBoardPicker(project),
      setBoardWanted: (board, wanted) => session.setBoardWanted(board, wanted),
      refreshBoard: (board) => session.refreshBoard(board),
      preparePlanning: (query) => session.preparePlanning(query),
      planningItem: (id) => session.planningItem(id),
      planningStep: (request) => session.planningStep(request),
      planningFacts: (issue) => session.planningFacts(issue),
      planningChoices: (query) => session.planningChoices(query),
      planningMove: (request) => session.planningMove(request),
      prepareSprint: (query) => session.prepareSprint(query),
      sprintCard: (id) => session.sprintCard(id),
      sprintStep: (request) => session.sprintStep(request),
      sprintFacts: (issue) => session.sprintFacts(issue),
      sprintChoices: (query) => session.sprintChoices(query),
      find: (query) => session.find(query),
      startJiraSearch: (text) => session.startJiraSearch(text),
      moreJiraSearch: (number) => session.moreJiraSearch(number),
      recheckJiraSearch: (number) => session.recheckJiraSearch(number),
      cancelJiraSearch: () => session.cancelJiraSearch(),
      settingsCopy: () => session.settingsCopy(),
      readSettings: () => session.readSettings(),
      loadSettingsChoices: () => session.loadSettingsChoices(),
      checkSettings: (change) => session.checkSettings(change),
      saveSettings: (reviewId) => session.saveSettings(reviewId),
      checkToken: (token) => session.checkToken(token),
      saveToken: (confirmed) => session.saveToken(confirmed),
      forgetSettings: () => session.forgetSettings(),
      realChanges: (request) => session.realChanges(request),
      disconnectPlan: () => session.disconnectPlan(),
      disconnect: (shown) => session.disconnect(shown),
      onChanges: (listener) => session.onChanges(listener),
      requestUse: () => session.requestUse(),
      changesAvailable: () => session.changesAvailable(),
      readChanges: (issueId) => session.readChanges(issueId),
      allowedStatusChanges: (issueId) => session.allowedStatusChanges(issueId),
      changeStatus: (issueId, list, changeId) => session.changeStatus(issueId, list, changeId),
      moveIssues: (request) => session.moveIssues(request),
      columnMoves: (issueId, statusIds) => session.columnMoves(issueId, statusIds),
      searchPeople: (issueId, query, startAt) => session.searchPeople(issueId, query, startAt),
      assigneeMenuOpened: (issueId) => session.assigneeMenuOpened(issueId),
      assignIssue: (issueId, accountId) => session.assignIssue(issueId, accountId),
      assignToMe: (issueId) => session.assignToMe(issueId),
      unassignIssue: (issueId) => session.unassignIssue(issueId),
      labelChoices: (issueId, query) => session.labelChoices(issueId, query),
      changeLabel: (issueId, label, add) => session.changeLabel(issueId, label, add),
      parentChoices: (issueId, query) => session.parentChoices(issueId, query),
      changeParent: (issueId, parentId) => session.changeParent(issueId, parentId),
      saveDraft: (issueId, text, editNo) => session.saveDraft(issueId, text, editNo),
      readDraft: (issueId) => session.readDraft(issueId),
      postComment: (issueId, acceptUnchecked, acceptRepost) => session.postComment(issueId, acceptUnchecked, acceptRepost),
      checkChange: (localId) => session.checkChange(localId),
      cancelChange: (localId) => session.cancelChange(localId),
      quitQuestion: () => session.quitQuestion(),
      stopQueue: () => session.stopQueue(),
      closeUnclearChange: (localId, warningAccepted) => session.closeUnclearChange(localId, warningAccepted),
      dismissChangeMessage: (localId) => session.dismissChangeMessage(localId),
      close: () => track((async () => session.close())()),
    };
  };
}
