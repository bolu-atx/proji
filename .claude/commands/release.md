---
description: Make a draft GitHub release of proji (version X.Y.Z) with a TL;DR, its pull requests and commits
argument-hint: X.Y.Z
---

Make a draft release of proji version $ARGUMENTS. Follow `docs/verification.md#releases`.

1. Check that `nsh.json`'s `version` is $ARGUMENTS. If it is not, stop and ask: raising it needs its own pull request.
2. Run `scripts/release-changes.sh` and read its pull request list. Open a pull request with `gh pr view N` only when its title is not clear.
3. Write the TL;DR to a file in the scratchpad, not in the repo. Use 3 to 6 bullets for the people who use the app: what they can now do, and what is fixed. Put the biggest change first. Use short, plain sentences. Name no internal stories, files or tests. Show it to the user.
4. Run `scripts/publish-release.sh $ARGUMENTS <tldr file>` in the background. It takes more than 10 minutes: it runs the gate, builds, pushes the tag and creates the draft.
5. Report the draft's URL. Do not publish the draft: the user does that.
