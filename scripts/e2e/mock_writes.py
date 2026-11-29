#!/usr/bin/env python3
"""The write routes of the mock Jira (stories 8.1 to 8.4). Standard library only.

`mock_jira.py` imports this file and asks `is_route` whether a request belongs here, `answer`
for the reply, `rule_context` for a rule's `when`, and `records` for `GET /__e2e/writes`. A
live Jira write is NOT approved: this only accepts the local-test-server client's requests
(`ext/jira/src/writes/apply.rs`, `reads.rs`).

OFF BY DEFAULT. Every route here exists only if the fixture has a `"writes"` object. Without
it the write paths are unknown requests, as before, so no existing scenario changes.

Writes (no query string): POST `/rest/api/3/issue/<ID>/transitions` with
`{"transition":{"id":".."}}`; PUT `.../issue/<ID>/assignee` with `{"accountId":".."}` or
`{"accountId":null}`; POST `.../issue/<ID>/comment` with `{"body": <ADF document>}`; POST
`/rest/agile/1.0/sprint/<S>/issue`, `/rest/agile/1.0/backlog/issue`,
`/rest/agile/1.0/backlog/<B>/issue` and `/rest/agile/1.0/board/<B>/issue` with `{"issues":[..]}`
and, but for the plain backlog route, at most one rank anchor; PUT `/rest/agile/1.0/issue/rank`
with `{"issues":[..]}` and exactly one anchor. An anchor is `rankBeforeIssue` or
`rankAfterIssue` (an issue ID); `rankCustomFieldId` is optional. At most 50 issues, none repeated.

Reads: GET `.../issue/<ID>/transitions?expand=transitions.fields`, exactly; GET
`/rest/api/3/user/assignable/search` with `issueId`, `query`, `maxResults` (1 to 50) and
`startAt`, each once. The comment page is `mock_jira.py`'s existing GET route, so a posted
comment appears in it.

A key instead of an ID, an unknown or missing body key, an unknown change or account, an empty
or over-long comment, a non-document body, over 50 issues, a repeated issue, and both anchors (or
none on the rank route) answer 400 AND log `unknown mock request:`, so the runner fails the
scenario. A well-formed request for a missing issue, board, sprint or change is a 404. The log
never holds a body, query value, header, name or address.

A successful write changes the fixture in memory, so later reads, searches, delta syncs and
board lists show it. It sets `updated`; a status change also sets `changed`. One issue stays in
at most one sprint or backlog across boards; rank keeps order in the lists that hold the anchor;
the same comment twice makes two comments with new IDs.

The fixture (optional): `"writes": {"transitions": [{"id", "name", "isAvailable",
"hasScreen", "to": {"id", "name", "statusCategory": {"key"}}, "fields": {..}}],
"people": [{"accountId"?, "displayName", "active"}], "comment_id_start": 6000}`. An
issue's own `"transitions"` replaces the shared list. A change with a screen or a required field
without a default value "needs fields"; one with `isAvailable` false is refused.
See `fixtures/jira-writes.json`.

Rules: the existing keys work, and `when` may name `issue`, `board` or `sprint`. `apply: false`
validates and changes nothing (a chosen status, a 429 or 503 with `Retry-After`, a redirect).
`drop: true` closes the connection with no reply, after applying (or with `apply: false`,
before). `partial: {"<id>": <status>}` answers 207 and applies only the 200s. `delay` applies
the write and answers late.

The record: `GET /__e2e/writes` (test control, no sign-in) answers `{"writes": [...]}`, one
entry per write that reached this module, in order: `seq`, `method`, `path`, `kind`, `at`,
`status`, `applied`, `dropped`, `issues`, `applied_issues`, `body_len`, `body_sha256`. It never
holds the Authorization header, the token, an email, a name or body text: only the body's
length and SHA-256.
"""
import hashlib
import re
import sys
import urllib.parse
from datetime import UTC, datetime

import mock_boards

MAX_BATCH = 50
MAX_COMMENT_CHARS = 30_000

TRANSITIONS = re.compile(r"^/rest/api/3/issue/([^/]+)/transitions$")
ASSIGNEE = re.compile(r"^/rest/api/3/issue/([^/]+)/assignee$")
COMMENT = re.compile(r"^/rest/api/3/issue/([^/]+)/comment$")
ASSIGNABLE = re.compile(r"^/rest/api/3/user/assignable/search$")
SPRINT_ISSUES = re.compile(r"^/rest/agile/1.0/sprint/([^/]+)/issue$")
BACKLOG = re.compile(r"^/rest/agile/1.0/backlog/issue$")
BOARD_BACKLOG = re.compile(r"^/rest/agile/1.0/backlog/([^/]+)/issue$")
BOARD_ISSUES = re.compile(r"^/rest/agile/1.0/board/([^/]+)/issue$")
RANK = re.compile(r"^/rest/agile/1.0/issue/rank$")

# (method, path, kind). A route matches by method and path only: a wrong or missing query name
# is answered with 400 and logged, so the runner fails the scenario (the module text).
ROUTES = (
    ("GET", TRANSITIONS, "changes"),
    ("POST", TRANSITIONS, "transition"),
    ("PUT", ASSIGNEE, "assignee"),
    ("POST", COMMENT, "comment"),
    ("GET", ASSIGNABLE, "assignable"),
    ("POST", SPRINT_ISSUES, "sprint"),
    ("POST", BACKLOG, "backlog"),
    ("POST", BOARD_BACKLOG, "board-backlog"),
    ("POST", BOARD_ISSUES, "board"),
    ("PUT", RANK, "rank"),
)

BATCH_KINDS = frozenset({"sprint", "backlog", "board-backlog", "board", "rank"})
RANK_KEYS = frozenset({"issues", "rankBeforeIssue", "rankAfterIssue", "rankCustomFieldId"})
# The exact query names of the two reads. Each once; the transitions read needs its one name.
CHANGES_QUERY = [("expand", "transitions.fields")]
ASSIGNABLE_QUERY = frozenset({"issueId", "query", "maxResults", "startAt"})
ASSIGNABLE_PAGE = 50
MAX_NUMERIC_ID_LEN = 20
MAX_ACCOUNT_ID_LEN = 128


def writes_of(data):
    """The fixture's `writes` object, or None: a fixture without it has no write routes."""
    found = data.get("writes")
    return found if isinstance(found, dict) else None


def enabled(data):
    """True only if the fixture turns the write routes on."""
    return writes_of(data) is not None


def match(method, path):
    """(kind, path match) of a route of this file, or None. The query is not checked here."""
    for known, pattern, kind in ROUTES:
        if method != known:
            continue
        found = pattern.fullmatch(path)
        if found is not None:
            return kind, found
    return None


def is_route(method, path):
    """True for a method and path of this file. `mock_jira.py` also checks `enabled`."""
    return match(method, path) is not None


def rule_context(method, path):
    """The `when` values of a scenario rule for a write route: `issue`, `board` or `sprint`.

    None for another path, so such a rule never matches it, like `mock_boards.rule_context`."""
    found = match(method, path)
    if found is None:
        return None
    kind, parts = found
    if not parts.groups():
        return {}
    value = parts.group(1)
    if kind in ("board", "board-backlog"):
        key = "board"
    elif kind == "sprint":
        key = "sprint"
    else:
        key = "issue"
    return {key: int(value)} if numeric(value) else {key: value}


def records(fixture):
    """The write record: a copy, so a reader cannot change it."""
    with fixture.lock:
        return [dict(entry) for entry in getattr(fixture, "write_log", [])]


def numeric(value):
    """True for digits only, 1 to 20 of them, never a key."""
    return (
        isinstance(value, str)
        and value.isascii()
        and value.isdigit()
        and 0 < len(value) <= MAX_NUMERIC_ID_LEN
    )


def account_ok(value):
    """True for an account ID: not empty, within the limit, with no control characters."""
    return (
        isinstance(value, str)
        and 0 < len(value) <= MAX_ACCOUNT_ID_LEN
        and not any(ord(char) < 32 or ord(char) == 127 for char in value)
    )


def stamp():
    """The time of this write as a Jira stamp. Never `@now`: it moves on with every reply."""
    return datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%S.000+0000")


def touch(issue):
    """Set `updated` as Jira would: the time of the write."""
    issue.setdefault("fields", {})["updated"] = stamp()


def record(fixture, method, path, kind, status, raw, asked, applied, drop):
    """Keep one write, without its body text, headers, token, email or names."""
    entries = getattr(fixture, "write_log", None)
    if entries is None:
        entries = []
        fixture.write_log = entries
    body = raw or b""
    entries.append(
        {
            "seq": len(entries) + 1,
            "method": method,
            "path": path,
            "kind": kind,
            "at": datetime.now(UTC).isoformat(timespec="milliseconds"),
            # The write's own status, before a scenario rule replaces it.
            "status": status,
            "applied": bool(applied),
            "dropped": bool(drop),
            "issues": list(asked),
            "applied_issues": [item for item in asked if item in applied],
            "body_len": len(body),
            "body_sha256": hashlib.sha256(body).hexdigest(),
        }
    )


def mark_unknown(log, method, path, why):
    """Record a bad write the way an unknown route is recorded: the runner then fails."""
    text = f"unknown mock request: {method} {path} ({why})"
    log(text)
    print(text, file=sys.stderr, flush=True)


def refuse(fixture, method, path, kind, raw, status, why, drop, log, asked=()):
    """Answer a refused write and record it as not applied."""
    record(fixture, method, path, kind, status, raw, asked, (), drop)
    if status == 400:
        mark_unknown(log, method, path, why)
    return status, {"errorMessages": [why]}, drop


def succeed(fixture, method, path, kind, raw, status, payload, asked, applied, drop):
    """Answer an accepted write and record what it changed."""
    record(fixture, method, path, kind, status, raw, asked, applied, drop)
    return status, payload, drop


def changes_of(fixture, issue):
    """The issue's transitions: its own list if it has one, else the shared catalogue."""
    writes = writes_of(fixture.data) or {}
    listed = issue.get("transitions", writes.get("transitions", []))
    return listed if isinstance(listed, list) else []


def people_of(fixture):
    listed = (writes_of(fixture.data) or {}).get("people", [])
    return listed if isinstance(listed, list) else []


def change_entry(change):
    """One transition as the reply holds it. `fields` is always there: we asked for the expand."""
    entry = {
        "id": str(change.get("id")),
        "name": change.get("name") if isinstance(change.get("name"), str) else "",
        "isAvailable": bool(change.get("isAvailable", False)),
        "hasScreen": bool(change.get("hasScreen", False)),
    }
    entry["to"] = change.get("to") if isinstance(change.get("to"), dict) else {}
    entry["fields"] = change.get("fields") if isinstance(change.get("fields"), dict) else {}
    return entry


def change_needs_fields(change):
    """True if the change has a screen or a required field with no default value.

    Unreadable field data counts as needing more, never as none, like the app's rule."""
    if bool(change.get("hasScreen", False)):
        return True
    fields = change.get("fields")
    if not isinstance(fields, dict):
        return True
    for field in fields.values():
        if not isinstance(field, dict):
            return True
        if field.get("required", True) and not field.get("hasDefaultValue", False):
            return True
    return False


def adf_text(value):
    """The text of an ADF body, for the empty and length checks only."""
    if isinstance(value, dict):
        if value.get("type") == "text" and isinstance(value.get("text"), str):
            return value["text"]
        return "".join(adf_text(item) for item in value.values())
    if isinstance(value, list):
        return "".join(adf_text(item) for item in value)
    return ""


def next_comment_id(fixture):
    """The next comment ID: above every comment in the fixture and `comment_id_start`."""
    writes = writes_of(fixture.data) or {}
    highest = 0
    try:
        highest = int(writes.get("comment_id_start", 0))
    except (TypeError, ValueError):
        highest = 0
    for issue in fixture.issues.values():
        for comment in issue.get("comments", []) or []:
            try:
                highest = max(highest, int(comment.get("id")))
            except (TypeError, ValueError):
                continue
    return str(highest + 1)


def author_of(fixture):
    """The signed-in fixture user, without an email."""
    myself = fixture.data.get("myself")
    if not isinstance(myself, dict):
        return {}
    author = {}
    for key in ("accountId", "displayName"):
        if isinstance(myself.get(key), str):
            author[key] = myself[key]
    return author


def find_person(fixture, account_id):
    """The fixture person with this account ID, or None. No email is kept."""
    for person in people_of(fixture):
        if isinstance(person, dict) and person.get("accountId") == account_id:
            kept = {"accountId": account_id}
            for key in ("displayName", "active"):
                if key in person:
                    kept[key] = person[key]
            return kept
    return None


def issue_list(value, fixture):
    """(ids, None) for a good issue list, or (None, why) for a bad one."""
    if not isinstance(value, list) or not value:
        return None, "no issues"
    if len(value) > MAX_BATCH:
        return None, "too many issues"
    if any(not numeric(item) for item in value):
        return None, "bad issue ID"
    if len(set(value)) != len(value):
        return None, "repeated issue"
    if any(item not in fixture.issues for item in value):
        return None, "no such issue"
    return list(value), None


def anchors(body, fixture, required):
    """(before, after, why) of a rank-shaped body. At most one anchor, digits only."""
    before = body.get("rankBeforeIssue")
    after = body.get("rankAfterIssue")
    if before is not None and after is not None:
        return None, None, "two rank anchors"
    for anchor in (before, after):
        if anchor is None:
            continue
        if not numeric(anchor) or anchor not in fixture.issues:
            return None, None, "bad rank anchor"
    if required and before is None and after is None:
        return None, None, "no rank anchor"
    field = body.get("rankCustomFieldId")
    if field is not None and not (
        (isinstance(field, int) and not isinstance(field, bool) and field > 0)
        or numeric(field)
    ):
        return None, None, "bad ranking field"
    return before, after, None


def batch_body(body, fixture, allowed, required_anchor):
    """(ids, before, after, why) of a rank-shaped write body."""
    if not isinstance(body, dict) or set(body) - allowed:
        return None, None, None, "unexpected body"
    ids, why = issue_list(body.get("issues"), fixture)
    if why:
        return None, None, None, why
    before, after, why = anchors(body, fixture, required_anchor)
    if why:
        return None, None, None, why
    return ids, before, after, None


# --- the order helpers. Every list is a list of issue IDs; see the module text. ---


def insert_at(order, ids, anchor, before):
    """Insert the IDs not already in `order`, next to the anchor or at the end."""
    moving = [item for item in ids if item not in order]
    if not moving:
        return list(order)
    if anchor is not None and anchor in order:
        at = order.index(anchor) + (0 if before else 1)
        return list(order[:at]) + moving + list(order[at:])
    return list(order) + moving


def place(order, ids, anchor, before):
    """Move the IDs already in `order` next to the anchor, keeping the order."""
    if anchor not in order:
        return list(order)
    moving = [item for item in ids if item in order]
    if not moving:
        return list(order)
    rest = [item for item in order if item not in moving]
    return insert_at(rest, moving, anchor, before)


def detach_board(board, ids):
    """Remove the IDs from one board's sprints and backlog (not its issue list)."""
    for sprint in board.get("sprints", []) or []:
        sprint["issues"] = [item for item in sprint.get("issues", []) if item not in ids]
    board["backlog"] = [item for item in board.get("backlog", []) if item not in ids]


def detach(section, ids):
    """Remove the IDs from every board's sprints and backlog: one sprint at a time."""
    for board in section.get("items", []):
        detach_board(board, ids)


def board_items(section):
    return section.get("items", []) if isinstance(section, dict) else []


def move_to_sprint(section, board, sprint, ids, before, after):
    """Put the IDs in one sprint and at the anchor on its board; leave every other list."""
    anchor = before if before is not None else after
    detach(section, ids)
    sprint["issues"] = insert_at(sprint.get("issues", []), ids, anchor, before is not None)
    board["issues"] = insert_at(board.get("issues", []), ids, anchor, before is not None)


def move_to_backlog(section, ids):
    """Clear every sprint, then add the IDs to the backlog of each board that holds them."""
    detach(section, ids)
    for board in board_items(section):
        here = [item for item in ids if item in board.get("issues", [])]
        board["backlog"] = insert_at(board.get("backlog", []), here, None, False)


def move_to_backlog_board(section, board, ids, before, after):
    """Take the IDs out of every other list, then put them in one board's backlog, at the anchor."""
    anchor = before if before is not None else after
    detach(section, ids)
    board["issues"] = insert_at(board.get("issues", []), ids, anchor, before is not None)
    board["backlog"] = insert_at(board.get("backlog", []), ids, anchor, before is not None)


def move_to_board(board, ids, before, after):
    """Put the IDs on one board, and in its backlog when no sprint of it holds them."""
    anchor = before if before is not None else after
    board["issues"] = insert_at(board.get("issues", []), ids, anchor, before is not None)
    in_sprint = {
        item for sprint in board.get("sprints", []) or [] for item in sprint.get("issues", [])
    }
    backlog = board.get("backlog", [])
    waiting = [item for item in ids if item not in in_sprint and item not in backlog]
    board["backlog"] = insert_at(backlog, waiting, anchor, before is not None)


def rank_lists(section, ids, anchor, before):
    """Reorder every list that holds the anchor: the board's issues, backlog and sprints."""
    for board in board_items(section):
        if anchor not in board.get("issues", []):
            continue
        board["issues"] = place(board.get("issues", []), ids, anchor, before)
        board["backlog"] = place(board.get("backlog", []), ids, anchor, before)
        for sprint in board.get("sprints", []) or []:
            sprint["issues"] = place(sprint.get("issues", []), ids, anchor, before)


# --- the reads ---


def read_changes(fixture, issue_id, query, log):
    """`GET /rest/api/3/issue/<ID>/transitions?expand=transitions.fields`."""
    method, path = "GET", f"/rest/api/3/issue/{issue_id}/transitions"
    pairs = urllib.parse.parse_qsl(query, keep_blank_values=True)
    if pairs != CHANGES_QUERY:
        mark_unknown(log, method, path, "unexpected query names")
        return 400, {"errorMessages": ["unexpected query"]}, False
    if not numeric(issue_id):
        mark_unknown(log, method, path, "the issue must be an ID")
        return 400, {"errorMessages": ["the issue must be an ID"]}, False
    issue = fixture.issues.get(issue_id)
    if issue is None:
        return 404, {"errorMessages": ["Issue does not exist or you do not have permission."]}, False
    return 200, {"transitions": [change_entry(change) for change in changes_of(fixture, issue)]}, False


def read_assignable(fixture, query, log):
    """`GET /rest/api/3/user/assignable/search`: one page of people, by display name."""
    method, path = "GET", "/rest/api/3/user/assignable/search"
    pairs = urllib.parse.parse_qsl(query, keep_blank_values=True)
    names = [name for name, _ in pairs]
    if len(names) != len(set(names)) or set(names) != ASSIGNABLE_QUERY:
        mark_unknown(log, method, path, "unexpected query names")
        return 400, {"errorMessages": ["unexpected query"]}, False
    values = dict(pairs)
    if not numeric(values["issueId"]):
        mark_unknown(log, method, path, "the issue must be an ID")
        return 400, {"errorMessages": ["the issue must be an ID"]}, False
    if values["issueId"] not in fixture.issues:
        return 404, {"errorMessages": ["Issue does not exist or you do not have permission."]}, False
    try:
        start = int(values["startAt"])
        size = int(values["maxResults"])
    except ValueError:
        mark_unknown(log, method, path, "bad paging")
        return 400, {"errorMessages": ["bad paging"]}, False
    if start < 0 or not 1 <= size <= ASSIGNABLE_PAGE:
        mark_unknown(log, method, path, "bad paging")
        return 400, {"errorMessages": ["bad paging"]}, False
    wanted = values["query"].casefold()
    found = [
        person
        for person in people_of(fixture)
        if isinstance(person, dict)
        and isinstance(person.get("displayName"), str)
        and person["displayName"].casefold().startswith(wanted)
    ]
    return 200, found[start : start + size], False


# --- the writes ---


def do_transition(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    issue_id = groups.group(1)
    asked = [issue_id]
    if query:
        return refuse(fixture, method, path, "transition", raw, 400, "a query string", drop, log, asked)
    if not numeric(issue_id):
        return refuse(fixture, method, path, "transition", raw, 400, "the issue must be an ID", drop, log, asked)
    issue = fixture.issues.get(issue_id)
    if issue is None:
        return refuse(fixture, method, path, "transition", raw, 404, "no such issue", drop, log, asked)
    if not isinstance(body, dict) or set(body) - {"transition"}:
        return refuse(fixture, method, path, "transition", raw, 400, "unexpected body", drop, log, asked)
    part = body.get("transition")
    if not isinstance(part, dict) or set(part) != {"id"} or not numeric(part.get("id")):
        return refuse(fixture, method, path, "transition", raw, 400, "the change must be an ID", drop, log, asked)
    change = next(
        (item for item in changes_of(fixture, issue) if str(item.get("id")) == part["id"]),
        None,
    )
    if change is None:
        return refuse(fixture, method, path, "transition", raw, 400, "no such change", drop, log, asked)
    if not bool(change.get("isAvailable", False)):
        return refuse(fixture, method, path, "transition", raw, 400, "the change is not available", drop, log, asked)
    if change_needs_fields(change):
        return refuse(fixture, method, path, "transition", raw, 400, "the change needs fields", drop, log, asked)
    target = change.get("to")
    category = target.get("statusCategory") if isinstance(target, dict) else None
    if (
        not isinstance(target, dict)
        or not isinstance(target.get("id"), str)
        or not numeric(target["id"])
        or not isinstance(target.get("name"), str)
        or not isinstance(category, dict)
        or not isinstance(category.get("key"), str)
    ):
        return refuse(fixture, method, path, "transition", raw, 400, "the change has no target", drop, log, asked)
    if not rule.get("apply", True):
        return succeed(fixture, method, path, "transition", raw, 204, None, asked, (), drop)
    issue["fields"]["status"] = {
        "id": target["id"],
        "name": target["name"],
        "statusCategory": dict(category),
    }
    issue["changed"] = stamp()
    touch(issue)
    return succeed(fixture, method, path, "transition", raw, 204, None, asked, asked, drop)


def do_assignee(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    issue_id = groups.group(1)
    asked = [issue_id]
    if query:
        return refuse(fixture, method, path, "assignee", raw, 400, "a query string", drop, log, asked)
    if not numeric(issue_id):
        return refuse(fixture, method, path, "assignee", raw, 400, "the issue must be an ID", drop, log, asked)
    issue = fixture.issues.get(issue_id)
    if issue is None:
        return refuse(fixture, method, path, "assignee", raw, 404, "no such issue", drop, log, asked)
    if not isinstance(body, dict) or set(body) != {"accountId"}:
        return refuse(fixture, method, path, "assignee", raw, 400, "unexpected body", drop, log, asked)
    value = body["accountId"]
    if value is None:
        person = None
    elif not account_ok(value) or value == "-1":
        return refuse(fixture, method, path, "assignee", raw, 400, "the assignee must be an account ID", drop, log, asked)
    else:
        person = find_person(fixture, value)
        if person is None:
            return refuse(fixture, method, path, "assignee", raw, 400, "no such person", drop, log, asked)
    if not rule.get("apply", True):
        return succeed(fixture, method, path, "assignee", raw, 204, None, asked, (), drop)
    issue["fields"]["assignee"] = person
    touch(issue)
    return succeed(fixture, method, path, "assignee", raw, 204, None, asked, asked, drop)


def do_comment(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    issue_id = groups.group(1)
    asked = [issue_id]
    if query:
        return refuse(fixture, method, path, "comment", raw, 400, "a query string", drop, log, asked)
    if not numeric(issue_id):
        return refuse(fixture, method, path, "comment", raw, 400, "the issue must be an ID", drop, log, asked)
    issue = fixture.issues.get(issue_id)
    if issue is None:
        return refuse(fixture, method, path, "comment", raw, 404, "no such issue", drop, log, asked)
    if not isinstance(body, dict) or set(body) != {"body"}:
        return refuse(fixture, method, path, "comment", raw, 400, "unexpected body", drop, log, asked)
    adf = body["body"]
    if (
        not isinstance(adf, dict)
        or adf.get("type") != "doc"
        or adf.get("version") != 1
        or not isinstance(adf.get("content"), list)
    ):
        return refuse(fixture, method, path, "comment", raw, 400, "the comment must be a document", drop, log, asked)
    text = adf_text(adf)
    if not text.strip():
        return refuse(fixture, method, path, "comment", raw, 400, "the comment is empty", drop, log, asked)
    if len(text) > MAX_COMMENT_CHARS:
        return refuse(fixture, method, path, "comment", raw, 400, "the comment is too long", drop, log, asked)
    if not rule.get("apply", True):
        return succeed(fixture, method, path, "comment", raw, 204, None, asked, (), drop)
    at = stamp()
    comment = {
        "id": next_comment_id(fixture),
        "author": author_of(fixture),
        "created": at,
        "updated": at,
        "body": adf,
    }
    issue.setdefault("comments", []).append(comment)
    touch(issue)
    return succeed(fixture, method, path, "comment", raw, 201, comment, asked, asked, drop)


def run_batch(fixture, method, path, kind, raw, ids, rule, action, drop):
    """Apply a batch write, or the 207 of a `partial` rule, and record it."""
    partial = rule.get("partial")
    if rule.get("apply", True) and isinstance(partial, dict):
        entries, applied = [], []
        for issue_id in ids:
            try:
                status = int(partial.get(issue_id, 503))
            except (TypeError, ValueError):
                status = 503
            entries.append(
                {"issueId": int(issue_id), "issueKey": fixture.issues[issue_id]["key"], "status": status}
            )
            if status == 200:
                applied.append(issue_id)
        if applied:
            action(applied)
        return succeed(fixture, method, path, kind, raw, 207, {"entries": entries}, ids, applied, drop)
    if not rule.get("apply", True):
        return succeed(fixture, method, path, kind, raw, 204, None, ids, (), drop)
    action(ids)
    return succeed(fixture, method, path, kind, raw, 204, None, ids, ids, drop)


def do_sprint(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    sprint_id = groups.group(1)
    if query:
        return refuse(fixture, method, path, "sprint", raw, 400, "a query string", drop, log)
    if not numeric(sprint_id):
        return refuse(fixture, method, path, "sprint", raw, 400, "the sprint must be an ID", drop, log)
    ids, before, after, why = batch_body(body, fixture, RANK_KEYS, False)
    if why:
        return refuse(fixture, method, path, "sprint", raw, 400, why, drop, log)
    section = mock_boards.section_of(fixture.data)
    if section is None:
        return refuse(fixture, method, path, "sprint", raw, 404, "no boards", drop, log, ids)
    found = None
    for board in board_items(section):
        sprint = mock_boards.find_sprint(board, sprint_id)
        if sprint is not None:
            found = (board, sprint)
            break
    if found is None:
        return refuse(fixture, method, path, "sprint", raw, 404, "no such sprint", drop, log, ids)
    board, sprint = found

    def action(accepted):
        move_to_sprint(section, board, sprint, accepted, before, after)
        for issue_id in accepted:
            touch(fixture.issues[issue_id])

    return run_batch(fixture, method, path, "sprint", raw, ids, rule, action, drop)


def do_backlog(fixture, method, path, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    if query:
        return refuse(fixture, method, path, "backlog", raw, 400, "a query string", drop, log)
    ids, _, _, why = batch_body(body, fixture, {"issues"}, False)
    if why:
        return refuse(fixture, method, path, "backlog", raw, 400, why, drop, log)
    section = mock_boards.section_of(fixture.data)
    if section is None:
        return refuse(fixture, method, path, "backlog", raw, 404, "no boards", drop, log, ids)

    def action(accepted):
        move_to_backlog(section, accepted)
        for issue_id in accepted:
            touch(fixture.issues[issue_id])

    return run_batch(fixture, method, path, "backlog", raw, ids, rule, action, drop)


def do_board_backlog(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    board_id = groups.group(1)
    if query:
        return refuse(fixture, method, path, "board-backlog", raw, 400, "a query string", drop, log)
    if not numeric(board_id):
        return refuse(fixture, method, path, "board-backlog", raw, 400, "the board must be an ID", drop, log)
    ids, before, after, why = batch_body(body, fixture, RANK_KEYS, False)
    if why:
        return refuse(fixture, method, path, "board-backlog", raw, 400, why, drop, log)
    section = mock_boards.section_of(fixture.data)
    board = mock_boards.find_board(section, board_id) if section is not None else None
    if board is None:
        return refuse(fixture, method, path, "board-backlog", raw, 404, "no such board", drop, log, ids)

    def action(accepted):
        move_to_backlog_board(section, board, accepted, before, after)
        for issue_id in accepted:
            touch(fixture.issues[issue_id])

    return run_batch(fixture, method, path, "board-backlog", raw, ids, rule, action, drop)


def do_board(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    board_id = groups.group(1)
    if query:
        return refuse(fixture, method, path, "board", raw, 400, "a query string", drop, log)
    if not numeric(board_id):
        return refuse(fixture, method, path, "board", raw, 400, "the board must be an ID", drop, log)
    ids, before, after, why = batch_body(body, fixture, RANK_KEYS, False)
    if why:
        return refuse(fixture, method, path, "board", raw, 400, why, drop, log)
    section = mock_boards.section_of(fixture.data)
    board = mock_boards.find_board(section, board_id) if section is not None else None
    if board is None:
        return refuse(fixture, method, path, "board", raw, 404, "no such board", drop, log, ids)

    def action(accepted):
        move_to_board(board, accepted, before, after)
        for issue_id in accepted:
            touch(fixture.issues[issue_id])

    return run_batch(fixture, method, path, "board", raw, ids, rule, action, drop)


def do_rank(fixture, method, path, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    if query:
        return refuse(fixture, method, path, "rank", raw, 400, "a query string", drop, log)
    ids, before, after, why = batch_body(body, fixture, RANK_KEYS, True)
    if why:
        return refuse(fixture, method, path, "rank", raw, 400, why, drop, log)
    section = mock_boards.section_of(fixture.data)
    if section is None:
        return refuse(fixture, method, path, "rank", raw, 404, "no boards", drop, log, ids)
    anchor = before if before is not None else after

    def action(accepted):
        rank_lists(section, accepted, anchor, before is not None)
        for issue_id in accepted:
            touch(fixture.issues[issue_id])

    return run_batch(fixture, method, path, "rank", raw, ids, rule, action, drop)


def answer(fixture, method, path, query, raw, body, rule, log):
    """(status, payload, drop) for a request of this file. A write is recorded, a read is not."""
    found = match(method, path)
    if found is None or not enabled(fixture.data):
        return 404, {"errorMessages": ["unsupported fixture request"]}, False
    kind, parts = found
    rule = rule if isinstance(rule, dict) else {}
    args = (query, raw, body, rule, log)
    with_id = {
        "transition": do_transition,
        "assignee": do_assignee,
        "comment": do_comment,
        "sprint": do_sprint,
        "board-backlog": do_board_backlog,
        "board": do_board,
    }
    with fixture.lock:
        if kind == "changes":
            return read_changes(fixture, parts.group(1), query, log)
        if kind == "assignable":
            return read_assignable(fixture, query, log)
        if kind in with_id:
            return with_id[kind](fixture, method, path, parts, *args)
        return (do_backlog if kind == "backlog" else do_rank)(fixture, method, path, *args)
