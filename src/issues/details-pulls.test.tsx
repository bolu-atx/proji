// Story 4.6: the details pane shows the issue's GitHub pull requests with their state in words, and a row opens the page on
// GitHub. None: no section. Not readable: Rust's sentence. Made-up data.
import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn } from "./bridge-client";
import { samplePull, sampleDetails } from "./sample-details";
import { openList } from "./test-driver";

const STORAGE = { "issues.view": "all", "issues.layout.all": "tree" };
const PULLS = [samplePull(3, "Add the export button", "draft"), samplePull(1, "Fix the date header", "merged")];

test("the pull requests show with their state in words, and a press opens the page on GitHub", async () => {
  const stand = createStandIn({ details: { "100": sampleDetails("100", { pullRequestsTitle: "2 pull requests", pullRequests: PULLS }) } });
  const { app, opened } = await openList({ stand, storage: STORAGE });
  await app.waitFor("id:details:pulls-title");
  for (const text of ["2 pull requests", "Add the export button", "Draft", "Merged", "example/app #3 · Updated Dec 3"]) expect(app.texts()).toContain(text);
  const url = "https://github.com/example/app/pull/3";
  expect(app.accessibility(`id:details:pull:${url}`)?.name).toBe("Pull request: Add the export button. Draft. example/app #3. Opens on GitHub.");
  await app.press(`id:details:pull:${url}`);
  await app.waitUntil(() => opened.length === 1);
  expect(opened).toEqual([url]);
  // The section comes after the properties and before the description.
  expect(app.layout("id:details:pulls-title")!.y).toBeLessThan(app.layout("id:details:description")!.y);
});

test("no pull requests: no section", async () => {
  const stand = createStandIn({ details: { "100": sampleDetails("100") } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitFor("id:details:description");
  expect(app.shows("id:details:pulls-title")).toBe(false);
  expect(app.shows("id:details:pulls-note")).toBe(false);
});

test("pull requests that Jira could not give: Rust's sentence, and the rest of the details stay", async () => {
  const note = "Pull requests could not be read from Jira.";
  const stand = createStandIn({ details: { "100": sampleDetails("100", { pullRequestsNote: note }) } });
  const { app } = await openList({ stand, storage: STORAGE });
  await app.waitFor("id:details:pulls-note");
  expect(app.texts()).toContain(note);
  expect(app.shows("id:details:description")).toBe(true);
});
