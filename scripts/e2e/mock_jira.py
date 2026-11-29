#!/usr/bin/env python3
"""A fake Jira Cloud for proji's end-to-end tests. Standard library only.

Adapted from ghit's scripts/e2e/mock_jira.py. It listens on 127.0.0.1 and a free port (or --port N),
and writes the port to --port-file. Everything it serves is made-up data and a clearly fake token.
Routes (anything else is an UNKNOWN request: the server logs a line that starts
with "unknown mock request:" and the runner fails the scenario):
  GET  /rest/api/3/myself
  GET  /rest/api/3/project/<KEY>
  GET  /rest/api/3/field
  GET  /rest/api/3/issue/<ID>          one issue by its numeric ID (story 4.1). One query name: `fields`
  GET  /rest/api/3/issue/<ID>/comment  its comments, oldest first. Query names: startAt, maxResults and
                                       orderBy (which must be `created`). Each name at most once
  GET  /rest/api/3/project/search     onboarding's project list: startAt, maxResults,
                                      orderBy and action, each at most once
  GET  /rest/api/3/priority/search    the site's priority order (story 4.3): startAt and maxResults,
                                      each exactly once. The fixture's "priorities" list gives the
                                      order. A fixture with none answers 404, as a site that refuses
                                      the read does: the sync still works and the order is unknown.
  POST /rest/api/3/search/jql         pages with nextPageToken, `fields` filter
  POST /rest/api/3/issue/bulkfetch    lookup by ID, issueErrors for some IDs
  GET  /rest/agile/1.0/board                       } the boards, sprints and board issues of
  GET  /rest/agile/1.0/board/<ID>/configuration    } story 7.1: six routes, in mock_boards.py,
  GET  /rest/agile/1.0/board/<ID>/sprint           } with their own query names and paging.
  GET  /rest/software/1.0/board/<ID>/issue         } A fixture without a "boards" section
  GET  /rest/software/1.0/board/<ID>/sprint/<S>/issue } answers 404 on all six, like a site
  GET  /rest/software/1.0/board/<ID>/backlog       } without Jira Software. See that file.
  GET  /rest/api/3/issue/<ID>/transitions          } the reads and writes of the write flows
  GET  /rest/api/3/user/assignable/search          } (stories 8.1 to 8.4), in mock_writes.py.
  POST /rest/api/3/issue/<ID>/transitions          } They exist ONLY if the fixture has a
  PUT  /rest/api/3/issue/<ID>/assignee             } "writes" object: without it every one is an
  POST /rest/api/3/issue/<ID>/comment              } unknown request, as before. See that file
  POST /rest/agile/1.0/sprint/<S>/issue            } for the routes, the fixture, the rules
  POST /rest/agile/1.0/backlog/issue               } and the write record.
  POST /rest/agile/1.0/backlog/<B>/issue           }
  POST /rest/agile/1.0/board/<B>/issue             }
  PUT  /rest/agile/1.0/issue/rank                  }
  POST /__e2e/rules                   test control: replace the scenario rules (no sign-in)
  POST /__e2e/mutate                  test control: change the data (no sign-in)
  GET  /__e2e/writes                  test control: the write record (no sign-in)
  POST /__e2e/shutdown                test control: stop the server (no sign-in)

The search checks the WHOLE JQL: the two forms that a sync sends, a full sync's
  project = "KEY" AND (statusCategory != Done OR statusCategoryChangedDate >= "-Nm")
  ORDER BY created ASC, key ASC
and a delta's, which adds `AND updated >= "-Dm"` after the scope (D is at least 9: one minute, the
overlap of 3 and the margin of 5 minutes, and at most one day more).
It applies the project, the filter (open, or the status category changed within the last N
minutes of the request time) and the order to the fixture's data. N must hold the 90 days and the
sync's margin of 60 minutes (129660), and at most one day more (a slow sync): any other N, and any
other JQL, is an UNKNOWN request (400). `updated` is the issue's `updated` field.
`statuscategorychangedate` is in a reply only if the request asked for it (the removal lookup does).
A fixture issue may be out of date for the search only: `"search_hidden": true` (the search leaves it
out, bulk fetch still has it) and `"search_stale": {"fields": {...}}` (the search shows these fields
changed back). A `mutate` op `patch` sets them, and `remove` deletes an issue. The ops of
`mock_boards.py` (`board_order`, `sprint_membership`, `sprint_state`) change a board's order, a
sprint's issues or a sprint's state; that module has the rest.
A fixture may list "generate" entries to make many issues from a seed (no huge file):
{"project": "APP", "first_id": 10000, "count": 450, "seed": 1}. Issue i is open, or closed
recently (changed 20 days ago: every 5th), or closed long ago (changed 150 days ago: every
7th, which wins). An issue may have "changed" (a time) for its status category change.

An unknown request is logged BEFORE the sign-in check, so an unknown path with
a bad token is still caught. These are unknown: a path that is not a route, a
query string on any route but the project search, a project search query with another
name or a repeated name, and any HTTP method that a
route does not accept. (The write routes, which exist only when the fixture turns them on,
check their query names and bodies after sign-in and answer 400 with the same log line; see
mock_writes.py.) The log never holds a query value, a body or a header. Every
known request needs the fixture's Basic auth pair.

A scenario may set "leak": {"form": F, "email": E} to write ONE form of the
fake token to the log, on purpose (scenarios that must fail, to prove that the
runner finds each form). F is plain, percent, b64-std-pad, b64-std-nopad,
b64-url-pad or b64-url-nopad. The Base64 forms encode `E:token` (default: the
fixture's email).

Scenario rules (--scenario FILE, JSON): {"rules": [{"match": "GET /path",
"status": 401, "body": {...}, "delay": 3.0, "bad_json": true, "unknown": true,
"times": 2, "headers": {"Retry-After": "120"},
"when": {"project": "OPS", "page": 2}, "after_page": {...}}],
"leak": {"form": "plain"}}. `when` limits a search rule to one project and/or one page (counted
from 1). `times` makes a rule work N times only ("fail N times, then work"): a rule with `times` that is
used up is skipped. `headers` are sent with the reply (for `Retry-After`). `after_page`
({"insert": {issue}}, {"patch": {"id": ..., "patch": {...}}} or {"remove": "id"}) changes the data once,
after that page is served. `match` is "METHOD PATH" with no query. Fixture
values like "@now-3h" become Jira timestamps at request time.
"""
import argparse
import base64
import json
import re
import sys
import urllib.parse
import threading
import time
from datetime import UTC, datetime, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

# scripts/e2e/run.sh starts this file with `python3 -I`, which leaves the script's folder out of
# sys.path. Add it, so that the board routes' module can be imported, and keep the import from
# writing a __pycache__ folder into the repository.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

import mock_boards  # noqa: E402  (it needs the path above)
import mock_writes  # noqa: E402

PROJECT_PATH = re.compile(r"^/rest/api/3/project/([A-Za-z][A-Za-z0-9_]*)$")
PROJECT_JQL = re.compile(r'project\s*=\s*"((?:[^"\\]|\\.)*)"')
PAGE_TOKEN = re.compile(r"^page-(\d+)$")
# The details of one issue (story 4.1): by ID only. A key is not a route.
ISSUE_PATH = re.compile(r"^/rest/api/3/issue/(\d+)$")
COMMENT_PATH = re.compile(r"^/rest/api/3/issue/(\d+)/comment$")
# The query names of those two routes, and no others.
ISSUE_QUERY = {"fields"}
COMMENT_QUERY = {"startAt", "maxResults", "orderBy"}
# 90 days and the margin of 60 minutes that the sync adds (ext/jira/src/sync/jql.rs).
MIN_MINUTES = 90 * 24 * 60 + 60
FULL_JQL = re.compile(
    r'^project = "([A-Za-z][A-Za-z0-9_]*)" AND \(statusCategory != Done OR '
    r'statusCategoryChangedDate >= "-(\d+)m"\) ORDER BY created ASC, key ASC$'
)
DELTA_JQL = re.compile(
    r'^project = "([A-Za-z][A-Za-z0-9_]*)" AND \(statusCategory != Done OR '
    r'statusCategoryChangedDate >= "-(\d+)m"\) AND updated >= "-(\d+)m" ORDER BY created ASC, key ASC$'
)
# One minute, the overlap of 3 and the margin of 5 minutes (ext/jira/src/sync/jql.rs).
MIN_DELTA_MINUTES = 1 + 3 + 5
NOW_FIELD = re.compile(r"^@now(?:([+-])(\d+)([mhd]))?$")


def parse_jql(jql):
    """(project, minutes, delta minutes or None) of the JQL of a sync, or None if it is not one."""
    full = FULL_JQL.match(jql)
    if full:
        return full.group(1), int(full.group(2)), None
    delta = DELTA_JQL.match(jql)
    if delta:
        return delta.group(1), int(delta.group(2)), int(delta.group(3))
    return None


def jira_stamp(at):
    return at.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%S.000+0000")


def resolve_now(value, now):
    """Replace `@now`, `@now-3h` and `@now-20d` strings in `value`."""
    if isinstance(value, dict):
        return {key: resolve_now(item, now) for key, item in value.items()}
    if isinstance(value, list):
        return [resolve_now(item, now) for item in value]
    if not isinstance(value, str):
        return value
    match = NOW_FIELD.match(value)
    if not match:
        return value
    sign, amount, unit = match.groups()
    if not sign:
        return jira_stamp(now)
    steps = {"m": timedelta(minutes=1), "h": timedelta(hours=1), "d": timedelta(days=1)}
    delta = steps[unit] * int(amount)
    return jira_stamp(now + delta if sign == "+" else now - delta)


def moment(value, now):
    """A fixture time as a datetime: `@now-3h` or a Jira stamp."""
    match = NOW_FIELD.match(value)
    if match:
        sign, amount, unit = match.groups()
        if not sign:
            return now
        steps = {"m": timedelta(minutes=1), "h": timedelta(hours=1), "d": timedelta(days=1)}
        delta = steps[unit] * int(amount)
        return now + delta if sign == "+" else now - delta
    return datetime.strptime(value, "%Y-%m-%dT%H:%M:%S.000+0000").replace(tzinfo=UTC)


def generate(spec):
    """Issues made from a seed: deterministic, ascending creation, many pages."""
    project, first, count = spec["project"], spec["first_id"], spec["count"]
    seed = spec.get("seed", 1)
    made = []
    for i in range(count):
        done_old = i % 7 == 6
        done_recent = (not done_old) and i % 5 == 4
        category = "done" if (done_old or done_recent) else ("new" if (i + seed) % 3 == 0 else "indeterminate")
        name = {"done": "Done", "new": "To Do", "indeterminate": "In Progress"}[category]
        # The status ID that the fixture issues carry too, for a board's column mapping.
        status_id = {"done": "5", "new": "1", "indeterminate": "3"}[category]
        created = f"@now-{200 * 1440 + (count - i) * 3}m"
        issue = {
            "id": str(first + i),
            "key": f"{project}-{i + 1}",
            "project": project,
            "fields": {
                "summary": f"Generated issue {i + 1} of {project}",
                "status": {"id": status_id, "name": name, "statusCategory": {"key": category}},
                "issuetype": {"id": "10001", "name": "Story", "hierarchyLevel": 0, "subtask": False},
                "labels": [],
                "assignee": None,
                "created": created,
                "updated": created,
            },
        }
        if done_old:
            issue["changed"] = "@now-150d"
        elif done_recent:
            issue["changed"] = "@now-20d"
        made.append(issue)
    return made


def leak_text(form, token, email):
    """One form of the fake token, for the scenarios that must fail."""
    raw = f"{email}:{token}".encode()
    std = base64.b64encode(raw).decode()
    url = base64.urlsafe_b64encode(raw).decode()
    forms = {
        "plain": token,
        "percent": urllib.parse.quote(token, safe=""),
        "b64-std-pad": std,
        "b64-std-nopad": std.rstrip("="),
        "b64-url-pad": url,
        "b64-url-nopad": url.rstrip("="),
    }
    return forms[form]


def authorized(header, auth):
    if not header or not header.startswith("Basic "):
        return False
    try:
        pair = base64.b64decode(header[6:]).decode()
    except (ValueError, UnicodeDecodeError):
        return False
    return pair == f"{auth['email']}:{auth['token']}"


def deep_update(target, patch):
    for key, value in patch.items():
        if isinstance(value, dict) and isinstance(target.get(key), dict):
            deep_update(target[key], value)
        else:
            target[key] = value


class Fixture:
    def __init__(self, data):
        self.data = data
        self.lock = threading.RLock()
        self.issues = {}
        for issue in data["issues"]:
            self.issues[issue["id"]] = issue
        for spec in data.get("generate", []):
            for issue in generate(spec):
                self.issues[issue["id"]] = issue

    @property
    def by_key(self):
        return {issue["key"]: issue for issue in self.issues.values()}

    def mutate(self, ops):
        """Test control: change the data. Returns an error text or None."""
        for op in ops:
            kind = op.get("op")
            if kind == "add":
                self.issues[op["issue"]["id"]] = op["issue"]
            elif kind == "patch":
                target = self.issues.get(op["id"])
                if target is None:
                    return "no such issue"
                deep_update(target, op["patch"])
            elif kind == "remove":
                if self.issues.pop(op["id"], None) is None:
                    return "no such issue"
            elif kind == "myself":
                self.data["myself"] = op["value"]
            elif kind == "bulk":
                self.data["bulk_errors"] = op.get("errors", [])
                self.data["bulk_missing"] = op.get("missing", [])
            elif kind == "link":
                self.data.setdefault("links", []).append(op["link"])
            elif kind in mock_boards.MUTATE_OPS:
                problem = mock_boards.mutate(self, op)
                if problem is not None:
                    return problem
            else:
                return "unknown op"
        return None

    def short(self, issue):
        """An issue as another issue names it: id, key and a few fields."""
        return {
            "id": issue["id"],
            "key": issue["key"],
            "fields": {
                "summary": issue["fields"]["summary"],
                "status": issue["fields"]["status"],
                "issuetype": issue["fields"]["issuetype"],
            },
        }

    def links_of(self, issue):
        """`issuelinks` of one issue, built from the fixture's link list. The
        same link shows on both issues: outward on the source, inward on the
        target."""
        entries = []
        for link in self.data.get("links", []):
            if link["from"] == issue["id"]:
                entries.append({"id": link["id"], "type": link["type"], "outwardIssue": self.end(link, "to")})
            elif link["to"] == issue["id"]:
                entries.append({"id": link["id"], "type": link["type"], "inwardIssue": self.end(link, "from")})
        return entries

    def end(self, link, side):
        """The far end of a link. An ID that is not in the fixture is an issue that Jira does not show: a
        stub with its ID and the link's `<side>_key` (default GONE-<ID>)."""
        found = self.issues.get(link[side])
        return self.short(found) if found else {"id": link[side], "key": link.get(f"{side}_key", f"GONE-{link[side]}")}

    def render(self, issue, wanted, now=None):
        """One issue as the API returns it. Only the requested fields are in
        `fields`. A field the fixture leaves out stays out: that is how "absent"
        differs from null."""
        fields = dict(issue["fields"])
        fields["project"] = self.data["projects"][issue["project"]]["short"]
        fields.setdefault("labels", [])
        if issue.get("parent"):
            parent = self.issues.get(issue["parent"])
            fields["parent"] = (
                self.short(parent) if parent else {"id": issue["parent"], "key": f"GONE-{issue['parent']}"}
            )
        fields["issuelinks"] = self.links_of(issue)
        if "statuscategorychangedate" in wanted:
            fields["statuscategorychangedate"] = jira_stamp(changed_at(issue, now or datetime.now(UTC)))
        if wanted:
            fields = {name: value for name, value in fields.items() if name in wanted}
        return {"id": issue["id"], "key": issue["key"], "fields": fields}


def changed_at(issue, now):
    """When the status category of the issue last changed."""
    return moment(issue.get("changed", issue["fields"]["updated"]), now)


def search(fixture, body, log, rule=None):
    """The paged search. It checks the whole JQL, filters, sorts and pages."""
    if not isinstance(body, dict):
        return 400, {"errorMessages": ["unreadable search body"]}
    jql = str(body.get("jql", ""))
    parsed = parse_jql(jql)
    if not parsed or parsed[0] not in fixture.data["projects"]:
        text = "unknown mock request: POST /rest/api/3/search/jql (unexpected JQL)"
        log(text)
        print(text, file=sys.stderr, flush=True)
        return 400, {"errorMessages": ["unexpected JQL"]}
    project, minutes, delta = parsed
    if not MIN_MINUTES <= minutes <= MIN_MINUTES + 24 * 60:
        text = "unknown mock request: POST /rest/api/3/search/jql (window outside the 90 days plus margin)"
        log(text)
        print(text, file=sys.stderr, flush=True)
        return 400, {"errorMessages": ["unexpected window"]}
    if delta is not None and not MIN_DELTA_MINUTES <= delta <= MIN_DELTA_MINUTES + 24 * 60:
        text = "unknown mock request: POST /rest/api/3/search/jql (delta window outside the overlap plus margin)"
        log(text)
        print(text, file=sys.stderr, flush=True)
        return 400, {"errorMessages": ["unexpected delta window"]}
    wanted = [name for name in body.get("fields", []) if isinstance(name, str)]
    now = datetime.now(UTC)
    cutoff = now - timedelta(minutes=minutes)
    updated_from = now - timedelta(minutes=delta) if delta is not None else None
    with fixture.lock:
        selected = [
            issue
            for issue in fixture.issues.values()
            if issue["project"] == project
            and not issue.get("search_hidden")
            and (
                issue["fields"]["status"]["statusCategory"]["key"] != "done"
                or changed_at(issue, now) >= cutoff
            )
            and (updated_from is None or moment(issue["fields"]["updated"], now) >= updated_from)
        ]
        selected.sort(key=lambda issue: (moment(issue["fields"]["created"], now), issue["key"]))
        size = int(fixture.data.get("page_size", 2))
        start = 0
        token = body.get("nextPageToken")
        if token is not None:
            found = PAGE_TOKEN.fullmatch(str(token))
            if not found:
                return 400, {"errorMessages": ["unknown nextPageToken"]}
            start = (int(found.group(1)) - 1) * size
            if start >= len(selected) or start < 0:
                return 400, {"errorMessages": ["unknown nextPageToken"]}
        chunk = selected[start : start + size]
        reply: dict[str, object] = {
            "issues": [fixture.render(stale_view(issue), wanted, now) for issue in chunk]
        }
        if start + size < len(selected):
            reply["nextPageToken"] = f"page-{start // size + 2}"
            reply["isLast"] = False
        else:
            reply["isLast"] = True
        after = (rule or {}).get("after_page")
        if after and not after.get("done"):
            after["done"] = True
            if "insert" in after:
                fixture.issues[after["insert"]["id"]] = after["insert"]
            if "patch" in after:
                target = fixture.issues.get(after["patch"]["id"])
                if target is not None:
                    deep_update(target, after["patch"]["patch"])
            if "remove" in after:
                fixture.issues.pop(after["remove"], None)
    return 200, reply


def stale_view(issue):
    """The issue as an out-of-date search shows it: `search_stale.fields` replace the real fields."""
    stale = issue.get("search_stale")
    if not stale:
        return issue
    shown = {**issue, "fields": dict(issue["fields"])}
    deep_update(shown["fields"], stale.get("fields", {}))
    return shown


def search_context(raw):
    """The project and the page (from 1) of a search request, for rules with `when`."""
    try:
        body = json.loads(raw) if raw else {}
        parsed = parse_jql(str(body.get("jql", "")))
        token = PAGE_TOKEN.fullmatch(str(body.get("nextPageToken"))) if body.get("nextPageToken") else None
        return {"project": parsed[0] if parsed else None, "page": int(token.group(1)) if token else 1}
    except (ValueError, AttributeError):
        return {}


def bulk(fixture, body):
    if not isinstance(body, dict) or not isinstance(body.get("issueIdsOrKeys"), list):
        return 400, {"errorMessages": ["unreadable bulk fetch body"]}
    ids = [str(item) for item in body["issueIdsOrKeys"]]
    if len(ids) > 100:
        return 400, {"errorMessages": ["too many issues"]}
    wanted = [name for name in body.get("fields", []) if isinstance(name, str)]
    failing = set(fixture.data.get("bulk_errors", []))
    missing = set(fixture.data.get("bulk_missing", []))
    issues, errors = [], []
    now = datetime.now(UTC)
    with fixture.lock:
        by_key = fixture.by_key
        for item in ids:
            if item in failing:
                errors.append({"id": item, "errorMessage": "try again later"})
                continue
            if item in missing:
                continue
            issue = fixture.issues.get(item) or by_key.get(item)
            if issue is not None:
                issues.append(fixture.render(issue, wanted, now))
    issues.sort(key=lambda issue: int(issue["id"]))
    return 200, {"issues": issues, "issueErrors": errors}


PRIORITY_PATH = "/rest/api/3/priority/search"
# The one query of the priority route. Both names are needed, each once. A value is never logged.
PRIORITY_QUERY = {"startAt", "maxResults"}

ROUTES = [
    ("GET", re.compile(r"^/rest/api/3/myself$")),
    ("GET", re.compile(r"^/rest/api/3/field$")),
    ("GET", PROJECT_PATH),
    ("GET", ISSUE_PATH),
    ("GET", COMMENT_PATH),
    ("POST", re.compile(r"^/rest/api/3/search/jql$")),
    ("POST", re.compile(r"^/rest/api/3/issue/bulkfetch$")),
    ("POST", re.compile(r"^/__e2e/(rules|mutate|shutdown)$")),
    ("GET", re.compile(r"^/__e2e/writes$")),
]


SEARCH_PATH = "/rest/api/3/project/search"
# The one query that a route has: onboarding's project list. Each name once. A value is never
# logged, and any other name is an unknown request.
SEARCH_QUERY = {"startAt", "maxResults", "orderBy", "action"}


def is_known(method, path, query, writes=False):
    """True only for a route and method that we serve, with no query string (but the project
    search, the board routes and, when the fixture turns them on, the write routes).

    A write route's query names are checked by mock_writes, which answers a bad one with 400
    and logs it; here the method and path are enough. The caller passes `writes`."""
    if mock_boards.is_route(method, path, query):
        return True
    if writes and mock_writes.is_route(method, path):
        return True
    if method == "GET" and path == SEARCH_PATH:
        names = [name for name, _ in urllib.parse.parse_qsl(query, keep_blank_values=True)]
        return len(names) == len(set(names)) and set(names) <= SEARCH_QUERY
    if method == "GET" and (ISSUE_PATH.fullmatch(path) or COMMENT_PATH.fullmatch(path)):
        allowed = ISSUE_QUERY if ISSUE_PATH.fullmatch(path) else COMMENT_QUERY
        names = [name for name, _ in urllib.parse.parse_qsl(query, keep_blank_values=True)]
        return len(names) == len(set(names)) and set(names) <= allowed
    if method == "GET" and path == PRIORITY_PATH:
        names = [name for name, _ in urllib.parse.parse_qsl(query, keep_blank_values=True)]
        return len(names) == len(set(names)) and set(names) == PRIORITY_QUERY
    if query:
        return False
    return any(method == known and pattern.fullmatch(path) for known, pattern in ROUTES)


def project_search(fixture, query):
    """`GET /rest/api/3/project/search`: a page of the projects, in the order of the key."""
    values = dict(urllib.parse.parse_qsl(query, keep_blank_values=True))
    try:
        start = int(values.get("startAt", "0"))
        size = min(int(values.get("maxResults", "50")), 100)
    except ValueError:
        return 400, {"errorMessages": ["bad paging"]}
    if start < 0 or size < 1:
        return 400, {"errorMessages": ["bad paging"]}
    everything = [fixture.data["projects"][key]["full"] for key in sorted(fixture.data["projects"])]
    page = everything[start : start + size]
    return 200, {
        "values": page,
        "startAt": start,
        "maxResults": size,
        "total": len(everything),
        "isLast": start + size >= len(everything),
    }


def issue_detail(fixture, issue_id, query):
    """`GET /rest/api/3/issue/<ID>?fields=a,b`: one issue with the requested fields. A field that the
    fixture leaves out stays out (absent is not null)."""
    values = dict(urllib.parse.parse_qsl(query, keep_blank_values=True))
    wanted = {name for name in values.get("fields", "").split(",") if name}
    with fixture.lock:
        issue = fixture.issues.get(issue_id)
        if issue is None:
            return 404, {"errorMessages": ["Issue does not exist or you do not have permission to see it."]}
        return 200, fixture.render(issue, wanted, datetime.now(UTC))


def issue_comments(fixture, issue_id, query):
    """`GET /rest/api/3/issue/<ID>/comment`: a page of the issue's `comments` (a list in the fixture),
    oldest first, at most `comment_page` (default 100) to a page."""
    values = dict(urllib.parse.parse_qsl(query, keep_blank_values=True))
    try:
        start = int(values.get("startAt", "0"))
        size = int(values.get("maxResults", "50"))
    except ValueError:
        return 400, {"errorMessages": ["bad paging"]}
    if start < 0 or size < 1 or values.get("orderBy") != "created":
        return 400, {"errorMessages": ["bad paging"]}
    with fixture.lock:
        issue = fixture.issues.get(issue_id)
        if issue is None:
            return 404, {"errorMessages": ["Issue does not exist or you do not have permission to see it."]}
        everything = issue.get("comments", [])
        size = min(size, int(fixture.data.get("comment_page", 100)))
        return 200, {
            "startAt": start,
            "maxResults": size,
            "total": len(everything),
            "comments": everything[start : start + size],
        }


def priority_search(fixture, query):
    """`GET /rest/api/3/priority/search`: a page of the fixture's priorities, in the fixture's order.
    A fixture without "priorities" answers 404."""
    listed = fixture.data.get("priorities")
    if listed is None:
        return 404, {"errorMessages": ["priorities are not available"]}
    values = dict(urllib.parse.parse_qsl(query, keep_blank_values=True))
    try:
        start = int(values["startAt"])
        size = min(int(values["maxResults"]), int(fixture.data.get("priority_page_size", 100)))
    except ValueError:
        return 400, {"errorMessages": ["bad paging"]}
    if start < 0 or size < 1:
        return 400, {"errorMessages": ["bad paging"]}
    return 200, {
        "values": listed[start : start + size],
        "startAt": start,
        "maxResults": size,
        "total": len(listed),
        "isLast": start + size >= len(listed),
    }


def route(fixture, method, path, body, log, rule=None, query=""):
    """(status, payload) for a known request."""
    if mock_boards.is_route(method, path, query):
        return mock_boards.answer(fixture, path, query)
    if method == "GET" and path == SEARCH_PATH:
        return project_search(fixture, query)
    if method == "GET" and path == PRIORITY_PATH:
        return priority_search(fixture, query)
    if method == "GET" and path == "/rest/api/3/myself":
        return 200, fixture.data["myself"]
    if method == "GET" and path == "/rest/api/3/field":
        return 200, fixture.data["fields"]
    issue = ISSUE_PATH.fullmatch(path)
    if method == "GET" and issue:
        return issue_detail(fixture, issue.group(1), query)
    comments = COMMENT_PATH.fullmatch(path)
    if method == "GET" and comments:
        return issue_comments(fixture, comments.group(1), query)
    project = PROJECT_PATH.fullmatch(path)
    if method == "GET" and project:
        found = fixture.data["projects"].get(project.group(1))
        if found is None:
            return 404, {"errorMessages": ["No project could be found with key"]}
        return 200, found["full"]
    if method == "POST" and path == "/rest/api/3/search/jql":
        return search(fixture, body, log, rule)
    if method == "POST" and path == "/rest/api/3/issue/bulkfetch":
        return bulk(fixture, body)
    return 404, {"errorMessages": ["unsupported fixture request"]}


def find_rule(rules, method, path, context=None):
    """The first rule for this request. A rule with `when` needs every key to be equal."""
    for rule in rules:
        if rule.get("match") != f"{method} {path}":
            continue
        if rule.get("times") is not None and rule["times"] <= 0:
            continue
        when = rule.get("when")
        if when and any((context or {}).get(key) != value for key, value in when.items()):
            continue
        return rule
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--port-file", required=True)
    parser.add_argument("--fixture", required=True)
    parser.add_argument("--scenario")
    parser.add_argument("--port", type=int, default=0)  # 0: a free port. Always 127.0.0.1
    args = parser.parse_args()
    try:
        fixture = Fixture(json.loads(Path(args.fixture).read_text()))
        scenario = json.loads(Path(args.scenario).read_text()) if args.scenario else {}
    except (OSError, ValueError, KeyError) as error:
        raise SystemExit(f"cannot read the fixture or scenario: {error}") from error
    state = {"rules": scenario.get("rules", [])}
    holder = {}
    lock = threading.Lock()

    def log(text):
        with lock:
            print(text, flush=True)

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format, *args):
            pass

        def handle_request(self):
            raw = self.rfile.read(int(self.headers.get("Content-Length", "0")))
            parts = urlsplit(self.path)
            path = parts.path
            writes_on = mock_writes.enabled(fixture.data)
            header = self.headers.get("Authorization")
            leak = scenario.get("leak")
            if leak:
                # Only for a scenario that must fail: one deliberate leak.
                email = leak.get("email", fixture.data["auth"]["email"])
                log("mock leak: " + leak_text(leak["form"], fixture.data["auth"]["token"], email))
            extra_headers = {}
            if path == "/rest/api/3/search/jql":
                context = search_context(raw)
            else:
                # A board rule may name a board, a sprint and a page; a write rule an
                # issue, a board or a sprint (`when`).
                context = mock_boards.rule_context(fixture.data, path, parts.query)
                if context is None:
                    context = mock_writes.rule_context(self.command, path)
            rule = find_rule(state["rules"], self.command, path, context)
            # Only a write rule of mock_writes asks for a dropped reply.
            drop = False
            # Unknown requests are logged before anything else, also with a bad
            # token. The log never holds a query value.
            if (rule and rule.get("unknown")) or not is_known(
                self.command, path, parts.query, writes_on
            ):
                note = " (with a query string)" if parts.query else ""
                text = f"unknown mock request: {self.command} {path}{note}"
                log(text)
                print(text, file=sys.stderr, flush=True)
                status, payload, bad_json = 404, {"errorMessages": ["unsupported fixture request"]}, False
            elif path.startswith("/__e2e/"):
                # Test control, from a scenario's client script. No sign-in: the server only
                # listens on 127.0.0.1 and serves made-up data.
                bad_json = False
                try:
                    body = json.loads(raw) if raw else {}
                except ValueError:
                    body = {}
                status, payload = 200, {"ok": True}
                if path == "/__e2e/rules":
                    state["rules"] = body.get("rules", [])
                elif path == "/__e2e/mutate":
                    with fixture.lock:
                        problem = fixture.mutate(body.get("ops", []))
                    if problem:
                        status, payload = 400, {"error": problem}
                elif path == "/__e2e/writes":
                    status, payload = 200, {"writes": mock_writes.records(fixture)}
                elif path == "/__e2e/shutdown":
                    threading.Thread(target=lambda: holder["server"].shutdown()).start()
            else:
                if not authorized(header, fixture.data["auth"]):
                    status, payload = 401, {"errorMessages": ["You are not authenticated"]}
                else:
                    try:
                        body = json.loads(raw) if raw else {}
                    except ValueError:
                        body = None
                    if writes_on and mock_writes.is_route(self.command, path):
                        status, payload, drop = mock_writes.answer(
                            fixture,
                            self.command,
                            path,
                            parts.query,
                            raw,
                            body,
                            rule,
                            log,
                        )
                    else:
                        status, payload = route(
                            fixture, self.command, path, body, log, rule, parts.query
                        )
                bad_json = False
                if rule:
                    if rule.get("times") is not None:
                        rule["times"] -= 1
                    extra_headers = rule.get("headers", {})
                    status = rule.get("status", status)
                    if "status" in rule or "body" in rule:
                        payload = rule.get("body", payload)
                    bad_json = bool(rule.get("bad_json"))
                    if rule.get("delay"):
                        time.sleep(float(rule["delay"]))
            if drop:
                # A scenario rule asked for a connection closed with no reply.
                log(f"mock {self.command} {path} dropped")
                self.close_connection = True
                return
            log(f"mock {self.command} {path} {status}")
            if bad_json:
                encoded = b"{this is not json"
            elif status == 204:
                encoded = b""  # a 204 has no body
            else:
                encoded = json.dumps(resolve_now(payload, datetime.now(UTC))).encode()
            try:
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(encoded)))
                for name, value in extra_headers.items():
                    self.send_header(str(name), str(value))
                self.end_headers()
                self.wfile.write(encoded)
            except (BrokenPipeError, ConnectionResetError):
                pass

        do_GET = handle_request
        do_POST = handle_request
        do_PUT = handle_request
        do_DELETE = handle_request
        do_PATCH = handle_request
        do_HEAD = handle_request
        do_OPTIONS = handle_request

    try:
        server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    except (OSError, OverflowError) as error:
        raise SystemExit(f"cannot listen on 127.0.0.1:{args.port}: {error}") from error
    holder["server"] = server
    server.daemon_threads = True
    port_file = Path(args.port_file)
    temporary = port_file.with_name(port_file.name + ".tmp")
    temporary.write_text(str(server.server_port))
    temporary.replace(port_file)
    server.serve_forever()


if __name__ == "__main__":
    main()
