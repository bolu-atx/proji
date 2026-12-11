// Links `proji://issue/<KEY>` (issue-link.ts): the parser, and the real Issues window with a stand-in for Rust. A link is
// handed to the app as the system hands it (`openWithUrl`). Nothing opens a browser or a database.

import { expect, test } from "nsh/test";

import { createStandInClient as createStandIn } from "./bridge-client";
import { issueKeyOfLink, linkOfIssue } from "./issue-link";
import { openList, selected } from "./test-driver";

test("only an issue link gives a key, in capitals", () => {
  expect(issueKeyOfLink("proji://issue/APP-143")).toBe("APP-143");
  expect(issueKeyOfLink("proji://issue/app-143")).toBe("APP-143");
  expect(issueKeyOfLink("PROJI://issue/APP-143/")).toBe("APP-143");
  expect(issueKeyOfLink("proji://issue/OPS_2-7?from=launcher")).toBe("OPS_2-7");
  expect(issueKeyOfLink(linkOfIssue("WEB-1"))).toBe("WEB-1");
  for (const bad of [
    "",
    "proji://issue/",
    "proji://issue/143",
    "proji://issue/APP-",
    "proji://issue/APP-1/2",
    "proji://issue/APP-1%0A",
    "proji://settings",
    "https://example.test/browse/APP-143",
    "proji://issue/APP-143 extra",
    `proji://issue/A${"B".repeat(300)}-1`,
  ]) {
    expect(issueKeyOfLink(bad)).toBe(null);
  }
});

test("a link to a saved issue selects it in the list", async () => {
  const { app } = await openList({ stand: createStandIn(), storage: { "issues.view": "all", "issues.layout.all": "tree" } });
  expect(selected(app, ["160"])).toBe(null); // not selected before the link
  await app.openWithUrl("proji://issue/app-160");
  await app.waitUntil(() => selected(app, ["160"]) === "160");
});

test("a link to an issue that is not saved opens it in Jira, and other links do nothing", async () => {
  const { app, opened } = await openList({ stand: createStandIn(), storage: { "issues.view": "all", "issues.layout.all": "tree" } });
  await app.openWithUrl("proji://settings");
  await app.openWithUrl("proji://issue/ZZZ-9");
  await app.waitUntil(() => opened.length > 0);
  expect(opened).toEqual(["https://example.test/browse/ZZZ-9"]);
});
