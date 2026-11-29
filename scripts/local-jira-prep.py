#!/usr/bin/env python3
"""Prepares the fixture for scripts/local-jira.sh. Standard library only. It runs no server.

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


def main():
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
    if shift:
        names = {"duedate"} | ({start} if start else set())
        for issue in data.get("issues", []):
            fields = issue.get("fields", {})
            for name in names:
                value = fields.get(name)
                if isinstance(value, str) and DAY.match(value):
                    fields[name] = (date.fromisoformat(value) + timedelta(days=shift)).isoformat()
    with open(args[1], "w", encoding="utf-8") as handle:
        json.dump(data, handle, ensure_ascii=False)
    print(f"email={email}")
    print(f"projects={','.join(projects)}")
    print(f"start={start}")
    print(f"token={token}")
    print(f"shifted={shift}")


main()
