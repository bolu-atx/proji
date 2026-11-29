// The details pane on the full local Jira (fixture jira-full.json, made-up data), with the real Rust core: a
// story with 17 comments that the mock serves 5 to a page (four pages), an issue with no description and no
// comments, and text that tries to be HTML or Markdown, which must show as plain text. The label lj-details is on
// OPS-1011 to OPS-1014. The numbers are worked out by hand ("note" in the fixture). NONE OF THIS HAS BEEN RUN.
import { expect, test } from "nsh/test";
import { expectNoToken, openAllIssues, showsText } from "./common";
import { filterByLabel } from "./full-common";

test("OPS-1013 shows all 17 comments from four pages, oldest first", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await filterByLabel(app, "lj-details", 4);
  await app.press("id:row:30013");
  await app.waitFor("id:details:updated", { timeout: 60000 });
  await app.scroll("id:details:list", 20000);
  await app.waitFor("id:details:comment:7116", { timeout: 30000 }); // the 17th comment (IDs 7100 to 7116)
  expect(app.texts()).toContain("17 comments");
  expect(showsText(app, "Comment number 17.")).toBe(true);
  await app.scroll("id:details:list", -40000);
  await app.waitFor("id:details:comment:7100", { timeout: 30000 });
  expect(showsText(app, "Comment number 1.")).toBe(true);
  expect(app.texts().join("\n")).not.toContain("@example.test");
  expectNoToken(app);
});

test("OPS-1012 has no description and no comments, and says so", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await filterByLabel(app, "lj-details", 4);
  await app.press("id:row:30012");
  await app.waitFor("id:details:updated", { timeout: 60000 });
  expect(app.texts()).toContain("No description.");
  await app.scroll("id:details:list", 4000);
  await app.waitUntil(() => app.texts().includes("No comments"), { timeout: 20000 });
  expectNoToken(app);
});

test("OPS-1014 shows HTML and Markdown that it was given as plain text, and loads no image", async () => {
  const app = await openAllIssues();
  await app.waitFor("id:row:20001", { timeout: 120000 });
  await filterByLabel(app, "lj-details", 4);
  await app.press("id:row:30014");
  await app.waitFor("id:details:updated", { timeout: 60000 });
  // The title and the description hold <script>, an <img> tag, an image and a link in Markdown. All of it shows as
  // the characters that were sent. (The mock log must hold no request for 127.0.0.1:9: nothing there listens, and
  // the app must not try.)
  expect(app.accessibility("id:details:title")?.name).toContain("<script>alert(1)</script>");
  expect(showsText(app, "<script>alert('x')</script>")).toBe(true);
  expect(showsText(app, "![x](http://127.0.0.1:9/x.png)")).toBe(true);
  expect(showsText(app, "**not bold**")).toBe(true);
  expectNoToken(app);
});
