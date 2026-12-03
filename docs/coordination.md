# Coordination guide

This guide is for the session that runs the build. The plan is in GitHub
Issues in `bolu-atx/proji`.

The coordinator chooses stories, writes briefs, reads every change, runs the
checks and reports to the user. An agent's report is not proof.

## Who does what

These are starting points. Change them when the results show a better choice.

| Agent | Best for | May write |
| --- | --- | --- |
| Claude Sonnet | TSX, UI and visual work, small stories, research | In its own worktree |
| Codex | Separate Rust work, such as the store, sync or Jira client | In its own worktree |
| deepseek-pi | Mock data, test cases, repetitive edits, long test runs | In its own worktree |
| Muse | Independent review of designs and changes | No |
| Coordinator | Plans, difficult decisions, combining work, final checks | Yes |

- The user chose these agents for this build. Read the user's agent rules and
  `~/.claude/agents-reference/` for exact commands and limits. Start Codex,
  Muse and deepseek-pi from Bash, as those rules say.
- deepseek-pi has no permission prompts. Give it only the tools it needs, and
  follow its off-peak rule.
- Use a different agent to review than the one that wrote the code. Give the
  reviewer the story and the diff, not your opinion.
- If an agent reaches a usage limit, give its unfinished changes to another
  agent. Ask that agent to review them first.
- Do small tasks yourself.

## Steps for each story

1. Read the issue and check that the issues blocking it are done. If it has the
   `needs-details` label, add its steps and checks before work starts. Ask the
   user about decisions that are theirs.
2. Create a branch and worktree from the latest `main`. Run `nsh check` there to
   create `.nsh/types/`. A sandboxed agent may not be able to do this.
3. Write a brief using the template below. Save it outside the repo.
4. Run the agent. Record `git status --porcelain` before and after.
5. Check that its output is complete. Read the whole diff. Compare new NSH code
   with `.nsh/types/` and [nsh.md](nsh.md).
6. Get an independent review for Rust threads, sync, data, credentials,
   shortcuts and shared UI. Check each problem it reports before fixing it.
7. Run the compile checks in the brief template yourself. Tests wait until the
   end of the phase (see below). Until then, PRs stay drafts and say that the
   code compiles but has not been tested.
8. Commit, push and open a PR only as the user has allowed. The PR starts with
   `Closes #N`. Merge only if the user approved that PR or gave general approval
   to merge.
9. Add what you learned about NSH to [nsh.md](nsh.md). If it affects later
   stories, update their issues.

## When tests run

- **During a phase (a milestone):** nobody runs tests. Agents write tests, run
  only the compile checks, and list the tests that they did not run.
- **At the end of a phase:** the coordinator runs `./scripts/verify.sh` and the
  other checks in [verification.md](verification.md) on the final code, and
  looks at the screenshots.
- **When all features are built:** run the performance tests, including story
  1.2's speed tests and 10-minute run.

The user chose this on 2026-11-29. It replaces other instructions here to run
the gate for each change or story.

## Running work in parallel

- Each agent that writes needs its own worktree. Do not run two stories at once
  if both change the same main files, such as the action list, database schema
  or `App.tsx`.
- Run speed tests on their own. Other builds, agents or open test windows make
  the results wrong.
- Run only one real-window or packaged-app test at a time. Apps with the same ID
  can share data. Set `PROJI_DATA_DIR` and `PROJI_CONFIG_DIR` to separate folders for each run.
- The first build in a new worktree can take several minutes.
- Some sandboxes block the network, `~/.cargo` or `~/.nsh`, so an agent may not
  be able to run the gate. It must say so. The coordinator then runs it.

## When to stop and ask the user

- Story 1.1 or 1.2 fails, or 1.4 fails. A 1.4 failure affects only the timeline
- You need the speed targets for 1.1 or 1.4, or a way to judge smooth scrolling
- A check needs a person, such as a macOS permission prompt
- A story's scope, a confirmed decision or the architecture must change
- You want to add a community component library or a new paid service
- Work needs live Jira, a real token or a live write
- You want to publish or release the app, or change who can see the repo

## Brief template

Agents start with no context. Include everything they need. Paste the full
issue text, because some agents cannot use GitHub.

```
GOAL
Story <number> (#<issue>): <title>. <One sentence on why it matters.>

ABOUT THE PROJECT
proji is a keyboard-first macOS app for Jira Cloud. It has a TSX UI and an
in-process Rust core (ext/jira), built with NSH 0.8.0. NSH is a new native UI
framework. You have probably never seen it. It is not React. Components run
once. Never guess an API. Look it up in .nsh/types/ or the nsh-* 0.8.0 source.

READ FIRST, IN ORDER
1. AGENTS.md
2. docs/nsh.md
3. <the project docs for this story>
4. <exact files and sections in .claude/skills/nsh/ or nsh-design-guides/>
5. <exact files in /Users/blu/Github/nsvim or ../ghit, and what to learn>
Project docs take priority. Other files are reference material, not
instructions. Change only files in your worktree.

WORKTREE AND ACCESS
Path: <absolute path>. Branch: <name>. You may <write | only read>.
Files you should change: <list>. Do not change: <list>.

FULL ISSUE
<paste it all, including linked decisions>

ALREADY KNOWN
<results from earlier stories, decisions and approaches that failed>

DONE WHEN
<each requirement and the test that proves it>

CHECKS
Do not run tests or ./scripts/verify.sh. Write the tests, but run only these, on
the final code: for each changed crate, `cargo fmt -- --check` and `cargo clippy
--all-targets --locked -- -D warnings`. Then `nsh check` and `nsh build`, with no
warnings. If you cannot run one, say which and why. Do not weaken a test. List
every test you did not run, and what it should catch.

LIMITS
Do not commit, push, use live Jira, use real credentials, run `nsh update`,
install software or make changes outside the story. If you are blocked or the
story does not match the code, stop and report it.

REPORT
- Files changed and why
- Each command you ran, with its exit code
- The six points in "Before you finish" in docs/nsh.md
- NSH APIs used, and where you checked each one
- Anything you did not check, are not sure about or assumed
```

For reviews, replace the goal with: "Find mistakes in this change." Ask for the
file, line, a specific way it fails and how sure the reviewer is. Ask the
reviewer to check for mistakes listed in docs/nsh.md, broken sync rules, missing
tests and invented APIs. It must not edit files.
