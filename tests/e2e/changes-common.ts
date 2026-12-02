// Shared by the tests of the changes scenario (stories 8.1 to 8.3). The fixture jira-writes.json has its own fake token.

import { expect } from "nsh/test";

import { type E2eApp, openAllIssues, showsText } from "./common";

export { type E2eApp, showsText };

/** The fake token of scripts/e2e/fixtures/jira-writes.json. It protects nothing. */
const WRITES_TOKEN = "FAKE-proji-e2e-token-writes-9f3a";

/** Opens the real app, waits for the saved issues, and shows All Issues (the mock account owns none). */
export async function openChangesApp(): Promise<E2eApp> {
  const app = await openAllIssues();
  await app.waitFor("id:row:9001", { timeout: 120000 });
  return app;
}

/** Selects an issue by a press on its row, and checks that the fake token is nowhere on screen or in Storage. */
export async function selectIssue(app: E2eApp, id: string) {
  await app.press(`id:row:${id}`);
  const everything = `${app.texts().join("\n")}\n${JSON.stringify(app.storage())}`;
  expect(everything).not.toContain(WRITES_TOKEN);
}

/** Waits until no change waits or is being sent (story 8.10). A closed menu only means that the change is queued, and closing the app
 * would cancel it. The short wait lets the screen read the new change first. */
export async function allSent(app: Awaited<ReturnType<typeof openChangesApp>>) {
  await app.wait(700);
  await app.waitUntil(() => !app.texts().some((text) => text.startsWith("Pending:") || text.includes("(pending)")), { timeout: 60000 });
}
