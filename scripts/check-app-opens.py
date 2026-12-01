"""Fails if a test file can open the real App.tsx without src/setup/open-app.ts.

The real app opens the user's real issue database (`Library.open`), can start a real sync and can run
`Setup.check()`: that can read the user's settings, run their `token_command`, read their credentials.json
(the token file) and call their Jira site. "Open in Jira" can open a real browser. So a test may open the
real App.tsx only through `openRealApp` (src/setup/open-app.ts), which replaces `Setup.check`, `Library.open`,
`Views.issueUrl` (it reads the settings file), `Onboarding.status` (it reads the settings), `Onboarding.open` (it
can save settings and a token), `openUrl` and `Clipboard.writeText`, and this script fails if the helper's `modules`
leave out any of them. The end-to-end tests in
tests/e2e are the one exception: scripts/e2e/run.sh starts them with its own mock server and settings.
probes/ are their own apps.

What it checks, in every .ts and .tsx file outside probes/, tests/e2e/ and the folders that hold no
source:
  1. Every `open(` call (a file that imports from "nsh/test") has a plain quoted path as its first
     argument, followed by `,` or `)`. A variable, a template string or `"a" + "b"` fails.
  2. No file renames `open` (`open as x`) or imports nsh/test as a namespace.
  3. A quoted relative path that points at the repository's App.tsx or at the repository folder (an app
     folder opens as its App.tsx) may appear only as the first argument of `openRealApp(`.
  4. The helper src/setup/open-app.ts has a `modules` option that names "Setup.check", "Library.open",
     "Views.issueUrl", "Onboarding.status", "Onboarding.open", openUrl and "Clipboard.writeText".
  6. The same for the change members of the Session (stories 8.1 to 8.3: onChanges, changesAvailable, readChanges, ... dismissChangeMessage):
     src/changes/stand-in.ts defines each one, imports no value from "jira", src/issues/stand-in.ts spreads it
     (...changes.session) and src/start/library-gate.ts passes each one on. A test can never post a comment, change a
     status or assign an issue through the real session.
  5. Settings (story 6.3) are members of the `Session` that `Library.open` gives. The stand-in session that
     the helper uses by default must answer every one of them without Rust, so a test can never run
     Disconnect, a save or a token check on real files: src/settings/sample-settings.ts defines each member and
     imports no value from "jira", src/issues/stand-in.ts spreads it into the session, and
     src/start/library-gate.ts passes each member on.
  7. `src/start/test-start-app.tsx` is the same app as App.tsx with stand-ins. Only `openStart`
     (src/start/start-bridge-client.ts) may name it in a string, and its `modules` must replace "Views.issueUrl",
     openUrl, "Clipboard.write" and "Clipboard.writeText". The entry starts nothing without `host.params.start`.
     This rule also reads native/ and tests/e2e.
  8. No file that App.tsx imports, directly or through other files, is a test, a test app, a bridge or a
     stand-in. Every relative import that it follows must lead to a file.
Run it from anywhere: `python3 -I scripts/check-app-opens.py`. It prints each problem, exits 1 if there is
one or if it cannot run, and 0 if all is fine. It runs no app code.
"""
import os
import re
import sys

ROOT = os.path.realpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
ALLOWED = {os.path.join(ROOT, "src", "setup", "open-app.ts")}
SKIP_DIRS = {".git", ".nsh", ".worktrees", "node_modules", "target", "probes", "assets", "ext"}
SKIP_PREFIXES = (os.path.join(ROOT, "tests", "e2e"),)
# These drivers open a test app that a test names with a `path` option, so their `open(` has no
# literal path. Rule 3 still stops a test from naming App.tsx there: only `openRealApp(` may.
VARIABLE_OPEN = {os.path.join(ROOT, "src", "layout", "test-driver.ts"), os.path.join(ROOT, "src", "shortcuts", "test-driver.ts")}
APP = os.path.join(ROOT, "App.tsx")

IMPORT_TEST = re.compile(r"""import\s+([^;]*?)\s+from\s+["']nsh/test["']""", re.S)
OPEN_CALL = re.compile(r"(?<![\w.$])open\s*\(")
OPEN_LITERAL = re.compile(r"""open\s*\(\s*(["'])([^"'\n]*)\1\s*[,)]""")
STRING = re.compile(r"""(["'])(\.{1,2}(?:/[^"'\n]*)?)\1""")


def points_at_app(base: str, text: str) -> bool:
    path = os.path.realpath(os.path.join(base, text))
    candidates = {path, path + ".tsx", path + ".ts", os.path.join(path, "App.tsx")}
    return APP in candidates or path == ROOT


def files():
    for folder, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS and not os.path.join(folder, d).startswith(SKIP_PREFIXES)]
        for name in names:
            if name.endswith((".ts", ".tsx")):
                yield os.path.join(folder, name)


REQUIRED_STAND_INS = (
    '"Setup.check"',
    '"Library.open"',
    '"Views.issueUrl"',
    '"Onboarding.status"',
    '"Onboarding.open"',
    "openUrl",
    '"Clipboard.writeText"',
)


def helper_problems() -> list:
    """The helper must replace every member that could reach the user's data or browser."""
    with open(os.path.join(ROOT, "src", "setup", "open-app.ts"), encoding="utf-8") as handle:
        text = handle.read()
    block = re.search(r"modules:\s*\{(.*?)\}\s*as never", text, re.S)
    if block is None:
        return ["src/setup/open-app.ts: no `modules: { ... } as never` option, so nothing is replaced"]
    return [
        f"src/setup/open-app.ts: `modules` does not replace {name}"
        for name in REQUIRED_STAND_INS
        if name not in block.group(1)
    ]


SESSION_MEMBERS = (
    "settingsCopy",
    "readSettings",
    "loadSettingsChoices",
    "checkSettings",
    "saveSettings",
    "checkToken",
    "saveToken",
    "forgetSettings",
    "realChanges",
    "disconnectPlan",
    "disconnect",
)


CHANGE_MEMBERS = (
    "onChanges",
    "changesAvailable",
    "readChanges",
    "allowedStatusChanges",
    "changeStatus",
    "moveIssues",
    "columnMoves",
    "searchPeople",
    "assigneeMenuOpened",
    "assignIssue",
    "assignToMe",
    "unassignIssue",
    "labelChoices",
    "changeLabel",
    "saveDraft",
    "readDraft",
    "postComment",
    "checkChange",
    "cancelChange",
    "quitQuestion",
    "stopQueue",
    "closeUnclearChange",
    "dismissChangeMessage",
)


def read(*parts: str) -> str:
    with open(os.path.join(ROOT, *parts), encoding="utf-8") as handle:
        return handle.read()


def session_problems() -> list:
    """Every Settings member of the Session has a stand-in that calls no Rust, and the gate passes it on."""
    stand_in = read("src", "settings", "sample-settings.ts")
    problems = []
    for line in stand_in.splitlines():
        if re.match(r"""\s*import\s+(?!type\b)[^;]*from\s+["']jira["']""", line):
            problems.append("src/settings/sample-settings.ts: import only types from jira: a value import could reach Rust")
    if "...settings.session" not in read("src", "issues", "stand-in.ts"):
        problems.append("src/issues/stand-in.ts: the stand-in session must spread the Settings stand-in (...settings.session)")
    gate = read("src", "start", "library-gate.ts")
    for name in SESSION_MEMBERS:
        if not re.search(rf"\b{name}\s*[:(]", stand_in):
            problems.append(f"src/settings/sample-settings.ts: no stand-in for Session.{name}")
        if f"session.{name}(" not in gate:
            problems.append(f"src/start/library-gate.ts: Session.{name} is not passed on")
    problems.extend(change_problems(gate))
    return problems


def change_problems(gate: str) -> list:
    """Every change member of the Session has a stand-in that calls no Rust, and the gate passes it on."""
    stand_in = read("src", "changes", "stand-in.ts")
    problems = []
    for line in stand_in.splitlines():
        if re.match(r"""\s*import\s+(?!type\b)[^;]*from\s+["']jira["']""", line):
            problems.append("src/changes/stand-in.ts: import only types from jira: a value import could reach Rust")
    if "...changes.session" not in read("src", "issues", "stand-in.ts"):
        problems.append("src/issues/stand-in.ts: the stand-in session must spread the change stand-in (...changes.session)")
    for name in CHANGE_MEMBERS:
        if not re.search(rf"\b{name}\s*[:(]", stand_in):
            problems.append(f"src/changes/stand-in.ts: no stand-in for Session.{name}")
        if f"session.{name}(" not in gate:
            problems.append(f"src/start/library-gate.ts: Session.{name} is not passed on")
    return problems


START_ENTRY = os.path.join("src", "start", "test-start-app.tsx")
START_OPENER = os.path.join("src", "start", "start-bridge-client.ts")
START_STAND_INS = ('"Views.issueUrl"', "openUrl:", '"Clipboard.write"', '"Clipboard.writeText"')
START_NAME = re.compile(r"""["'`][^"'`\n]*test-start-app[^"'`\n]*["'`]""")
COMMENT = re.compile(r"^\s*(?://|/?\*)")


def start_problems() -> list:
    """Only `openStart` opens the start test entry, with every outside call replaced."""
    problems = []
    if not re.search(r"start === undefined \? null : installStartBridge\(start\)", read(START_ENTRY)):
        problems.append(f"{START_ENTRY}: it must start nothing without `host.params.start`")
    opener = read(START_OPENER)
    block = re.search(r"\n  modules\(options: StartOptions\) \{(.*?)\n  \}\n", opener, re.S)
    for name in START_STAND_INS:
        if block is None or name not in block.group(1):
            problems.append(f"{START_OPENER}: `modules` does not replace {name}")
    if opener.count("modules: client.modules(options) as never") != 1 or len(OPEN_CALL.findall(opener)) != 1:
        problems.append(f"{START_OPENER}: `openStart` must be its only `open(`, with `client.modules(options)`")
    for folder, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
        for name in names:
            rel = os.path.relpath(os.path.join(folder, name), ROOT)
            if not name.endswith((".ts", ".tsx")) or rel == START_OPENER:
                continue
            for number, line in enumerate(read(rel).splitlines(), 1):
                if not COMMENT.match(line) and START_NAME.search(line):
                    problems.append(f"{rel}:{number}: only openStart may name the start test entry")
    return problems


IMPORTED = re.compile(r"""(?:\bfrom|\bimport)\s*\(?\s*["'](\.{1,2}/[^"']+)["']""")
TEST_ONLY = re.compile(r"^(?:test-|bridge-|start-bridge-|fake-|sample-|open-app\.|scenarios\.)|stand-in|-driver\.|\.test\.")


def import_problems() -> list:
    """No file that App.tsx reaches is for tests."""
    problems, seen, todo = [], set(), [APP]
    while todo:
        path = todo.pop()
        if path in seen:
            continue
        seen.add(path)
        rel = os.path.relpath(path, ROOT)
        if TEST_ONLY.search(os.path.basename(path)):
            problems.append(f"{rel}: App.tsx imports this test file (directly or through other files)")
        if not path.endswith((".ts", ".tsx")):
            continue
        for target in IMPORTED.findall(read(rel)):
            base = os.path.realpath(os.path.join(os.path.dirname(path), target))
            found = [p for p in (base, base + ".ts", base + ".tsx", os.path.join(base, "index.ts"), os.path.join(base, "index.tsx")) if os.path.isfile(p)]
            if not found:
                problems.append(f"{rel}: cannot follow the import {target}")
            todo.extend(found[:1])
    if len(seen) < 50:  # the app has far more files: the check did not follow them
        problems.append(f"App.tsx: only {len(seen)} imported files were found, so the import check does not work")
    return problems


def main() -> int:
    problems = []
    seen = 0
    if not all(os.path.isfile(p) for p in ALLOWED) or not os.path.isfile(APP):
        print("error: the helper src/setup/open-app.ts or App.tsx is missing", file=sys.stderr)
        return 1
    problems.extend(helper_problems())
    problems.extend(session_problems())
    problems.extend(start_problems())
    problems.extend(import_problems())
    for path in files():
        seen += 1
        if path in ALLOWED:
            continue
        rel = os.path.relpath(path, ROOT)
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
        imported = IMPORT_TEST.findall(text)
        for names in imported:
            if re.search(r"\bopen\s+as\b", names) or "* as" in names:
                problems.append(f"{rel}: do not rename `open` or import nsh/test as a namespace")
        if imported and path not in VARIABLE_OPEN:
            for match in OPEN_CALL.finditer(text):
                if not OPEN_LITERAL.match(text, match.start()):
                    line = text.count("\n", 0, match.start()) + 1
                    problems.append(f"{rel}:{line}: `open(` needs a plain quoted path as its first argument")
        for match in STRING.finditer(text):
            if not points_at_app(os.path.dirname(path), match.group(2)):
                continue
            before = text[: match.start()]
            if not re.search(r"openRealApp\s*\(\s*$", before):
                line = text.count("\n", 0, match.start()) + 1
                problems.append(f"{rel}:{line}: a path to App.tsx may appear only as the first argument of openRealApp()")
    if seen == 0:
        print("error: found no TypeScript files to check", file=sys.stderr)
        return 1
    for problem in problems:
        print(f"error: {problem}", file=sys.stderr)
    if problems:
        print(
            "error: only src/setup/open-app.ts may open the real App.tsx (it replaces Setup.check, Library.open, Views.issueUrl, Onboarding.status, Onboarding.open, openUrl and the clipboard). "
            "See docs/verification.md.",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # a crash must fail the gate
        print(f"error: the App.tsx open check crashed: {error!r}", file=sys.stderr)
        sys.exit(1)
