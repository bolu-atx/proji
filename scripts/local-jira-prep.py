#!/usr/bin/env python3
"""Helpers of scripts/local-jira.sh. Standard library only. It runs no server and no app.

    local-jira-prep.py bundle APP OUTDIR     checks the packaged app before the launcher starts it
    local-jira-prep.py FIXTURE OUT [--fixed-dates]

Reads FIXTURE (a mock Jira fixture), checks what scripts/local-jira.sh needs, writes OUT, and prints
`key=value` lines for the script (it never evals them):

    email=...           the sign-in email of the fixture (written to the made-up config.toml)
    projects=APP,OPS    the projects to sync: "local_jira"."projects", else every project key
    start=customfield_N the start date field: "local_jira"."start_date_field", else customfield_10015
                        if the field list has it, else empty
    token=FAKE-...      the fixture's fake token. It must start with FAKE: a fixture that holds anything
                        else is refused, so a real token can never be passed on by mistake
    shifted=N           how many days the dates moved (0 if none)

OUT is FIXTURE, except that the fixed calendar days (`duedate` and the start date field) move by the
number of days between the fixture's "anchor_date" and today on this Mac, so that "overdue" and "due
soon" stay true. `--fixed-dates` keeps them as written. Relative times (`@now-3d`) are not touched:
the mock resolves them.
"""
import json
import os
import re
import sys
from datetime import date, timedelta

DAY = re.compile(r"^\d{4}-\d{2}-\d{2}$")
EMAIL = re.compile(r"^[A-Za-z0-9._+-]+@[A-Za-z0-9.-]+$")
PROJECT = re.compile(r"^[A-Z][A-Z0-9_]*$")
FIELD = re.compile(r"^customfield_[0-9]+$")


def fail(text):
    print(f"error: {text}", file=sys.stderr)
    sys.exit(2)


APP_ID = "com.boluatx.proji.local"


def check_bundle(app, outdir):
    """Stops (exit 2) unless APP is the one bundle that the launcher may start. Prints `program=<path>`.

    The bundle ID decides where NSH keeps Storage and logs (nsh-engine storage.rs and logging.rs), so both
    IDs must be exactly APP_ID, the real app's ID must not be there, and app.json must not move the data
    or log folder (`dataDir`, `logDir`) or hold an update source. The program must be a real file of the
    bundle that is inside OUTDIR after symbolic links are resolved."""
    import plistlib

    out = os.path.realpath(outdir)
    if os.path.islink(app) or not app.endswith(".app") or not os.path.isdir(app):
        fail("the packaged app is not a plain .app folder")
    real = os.path.realpath(app)
    if not real.startswith(out + os.sep):
        fail("the packaged app is not inside the output folder")
    try:
        with open(os.path.join(real, "Contents", "Info.plist"), "rb") as handle:
            plist = plistlib.load(handle)
        with open(os.path.join(real, "Contents", "Resources", "nsh", "app.json"), encoding="utf-8") as handle:
            info = json.load(handle)
    except (OSError, ValueError) as error:
        fail(f"cannot read the bundle's Info.plist or app.json: {error}")
    if plist.get("CFBundleIdentifier") != APP_ID:
        fail("Info.plist does not hold exactly the bundle ID " + APP_ID)
    if not isinstance(info, dict) or info.get("id") != APP_ID:
        fail("Resources/nsh/app.json does not hold exactly the bundle ID " + APP_ID)
    for key in ("dataDir", "logDir"):
        if key in info:
            fail(f"app.json has {key}: the data or log folder would not follow the bundle ID")
    types = plist.get("CFBundleURLTypes", [])
    if not isinstance(types, list) or any(
        not isinstance(entry, dict) or not isinstance(entry.get("CFBundleURLSchemes"), list)
        or any(scheme != "proji" for scheme in entry["CFBundleURLSchemes"])
        for entry in types
    ):
        fail("Info.plist registers URL schemes other than proji")
    if os.path.lexists(os.path.join(real, "Contents", "Resources", "nsh", "assets", "nsh-updater.json")):
        fail("the bundle has an update source (nsh-updater.json)")
    exe = plist.get("CFBundleExecutable", "")
    if not isinstance(exe, str) or not exe or "/" in exe or exe.startswith("."):
        fail("Info.plist has no usable CFBundleExecutable")
    program = os.path.join(real, "Contents", "MacOS", exe)
    if os.path.islink(program) or not os.path.isfile(program) or not os.access(program, os.X_OK):
        fail("the program of the bundle is not a plain executable file")
    if not os.path.realpath(program).startswith(out + os.sep):
        fail("the program is not inside the output folder")
    print(f"program={program}")


def main():
    if sys.argv[1:2] == ["bundle"]:
        if len(sys.argv) != 4:
            fail("usage: local-jira-prep.py bundle APP OUTDIR")
        check_bundle(sys.argv[2], sys.argv[3])
        return
    args = [a for a in sys.argv[1:] if a != "--fixed-dates"]
    fixed = "--fixed-dates" in sys.argv[1:]
    if len(args) != 2:
        fail("usage: local-jira-prep.py FIXTURE OUT [--fixed-dates]")
    try:
        with open(args[0], encoding="utf-8") as handle:
            data = json.load(handle)
    except (OSError, ValueError) as error:
        fail(f"cannot read the fixture: {error}")
    auth = data.get("auth") or {}
    email, token = auth.get("email", ""), auth.get("token", "")
    if not EMAIL.match(email):
        fail("the fixture has no usable auth.email")
    if not token.startswith("FAKE") or not token.isprintable() or any(c in token for c in "\n\r"):
        fail("the fixture's token must be a clearly fake one that starts with FAKE")
    settings = data.get("local_jira") or {}
    projects = settings.get("projects") or sorted(data.get("projects", {}))
    if not projects or not all(PROJECT.match(str(p)) for p in projects):
        fail("the fixture has no usable list of projects")
    wanted = settings.get("start_date_field")
    listed = [f.get("id") for f in data.get("fields", []) if isinstance(f, dict)]
    start = wanted if wanted is not None else ("customfield_10015" if "customfield_10015" in listed else "")
    if start and not FIELD.match(start):
        fail("the start date field is not customfield_<digits>")

    shift = 0
    anchor = data.get("anchor_date")
    if anchor and not fixed:
        if not DAY.match(anchor):
            fail("anchor_date is not a calendar day")
        shift = (date.today() - date.fromisoformat(anchor)).days
    moved = False
    if shift:
        names = {"duedate"} | ({start} if start else set())
        for issue in data.get("issues", []):
            fields = issue.get("fields", {})
            for name in names:
                value = fields.get(name)
                if isinstance(value, str) and DAY.match(value):
                    fields[name] = (date.fromisoformat(value) + timedelta(days=shift)).isoformat()
                    moved = True
    with open(args[1], "w", encoding="utf-8") as handle:
        json.dump(data, handle, ensure_ascii=False)
    print(f"email={email}")
    print(f"projects={','.join(projects)}")
    print(f"start={start}")
    print(f"token={token}")
    print(f"shifted={shift if moved else 0}")


main()
