#!/usr/bin/env python3
"""A fake Jira Cloud for proji's end-to-end tests. Standard library only.

Adapted from ghit's scripts/e2e/mock_jira.py. It listens on 127.0.0.1 and a free
port, and writes that port to the file given with --port-file. Everything it
serves is made-up data and a clearly fake token.

Routes (anything else is an UNKNOWN request: the server logs a line that starts
with "unknown mock request:" and the runner fails the scenario):
  GET  /rest/api/3/myself
  GET  /rest/api/3/project/<KEY>
  GET  /rest/api/3/field
  GET  /rest/api/3/project/search     onboarding's project list: startAt, maxResults,
                                      orderBy and action, each at most once
  POST /rest/api/3/search/jql         pages with nextPageToken, `fields` filter
  POST /rest/api/3/issue/bulkfetch    lookup by ID, issueErrors for some IDs

An unknown request is logged BEFORE the sign-in check, so an unknown path with
a bad token is still caught. These are unknown: a path that is not a route, a
query string on any route but the project search, a project search query with another
name or a repeated name, and any HTTP method that a
route does not accept. The log never holds a query value or a header. Every
known request needs the fixture's Basic auth pair.

A scenario may set "leak": {"form": F, "email": E} to write ONE form of the
fake token to the log, on purpose (scenarios that must fail, to prove that the
runner finds each form). F is plain, percent, b64-std-pad, b64-std-nopad,
b64-url-pad or b64-url-nopad. The Base64 forms encode `E:token` (default: the
fixture's email).

Scenario rules (--scenario FILE, JSON): {"rules": [{"match": "GET /path",
"status": 401, "body": {...}, "delay": 3.0, "bad_json": true, "unknown": true}],
"leak": {"form": "plain"}}. `match` is "METHOD PATH" with no query. Fixture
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

PROJECT_PATH = re.compile(r"^/rest/api/3/project/([A-Za-z][A-Za-z0-9_]*)$")
PROJECT_JQL = re.compile(r'project\s*=\s*"((?:[^"\\]|\\.)*)"')
PAGE_TOKEN = re.compile(r"^page-(\d+)$")
NOW_FIELD = re.compile(r"^@now(?:([+-])(\d+)([mhd]))?$")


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


class Fixture:
    def __init__(self, data):
        self.data = data
        self.issues = {issue["id"]: issue for issue in data["issues"]}
        self.by_key = {issue["key"]: issue for issue in data["issues"]}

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
                other = self.issues[link["to"]]
                entries.append({"id": link["id"], "type": link["type"], "outwardIssue": self.short(other)})
            elif link["to"] == issue["id"]:
                other = self.issues[link["from"]]
                entries.append({"id": link["id"], "type": link["type"], "inwardIssue": self.short(other)})
        return entries

    def render(self, issue, wanted):
        """One issue as the API returns it. Only the requested fields are in
        `fields`. A field the fixture leaves out stays out: that is how "absent"
        differs from null."""
        fields = dict(issue["fields"])
        fields["project"] = self.data["projects"][issue["project"]]["short"]
        if issue.get("parent"):
            fields["parent"] = self.short(self.issues[issue["parent"]])
        fields["issuelinks"] = self.links_of(issue)
        if wanted:
            fields = {name: value for name, value in fields.items() if name in wanted}
        return {"id": issue["id"], "key": issue["key"], "fields": fields}


def search(fixture, body, log):
    if not isinstance(body, dict):
        return 400, {"errorMessages": ["unreadable search body"]}
    jql = str(body.get("jql", ""))
    match = PROJECT_JQL.search(jql)
    if not match or match.group(1) not in fixture.data["projects"]:
        return 400, {"errorMessages": ["unknown project in the JQL"]}
    wanted = [name for name in body.get("fields", []) if isinstance(name, str)]
    selected = [issue for issue in fixture.data["issues"] if issue["project"] == match.group(1)]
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
    reply = {"issues": [fixture.render(issue, wanted) for issue in chunk]}
    if start + size < len(selected):
        reply["nextPageToken"] = f"page-{start // size + 2}"
        reply["isLast"] = False
    else:
        reply["isLast"] = True
    return 200, reply


def bulk(fixture, body):
    if not isinstance(body, dict) or not isinstance(body.get("issueIdsOrKeys"), list):
        return 400, {"errorMessages": ["unreadable bulk fetch body"]}
    ids = [str(item) for item in body["issueIdsOrKeys"]]
    if len(ids) > 100:
        return 400, {"errorMessages": ["too many issues"]}
    wanted = [name for name in body.get("fields", []) if isinstance(name, str)]
    failing = set(fixture.data.get("bulk_errors", []))
    issues, errors = [], []
    for item in ids:
        if item in failing:
            errors.append({"id": item, "errorMessage": "try again later"})
            continue
        issue = fixture.issues.get(item) or fixture.by_key.get(item)
        if issue is not None:
            issues.append(fixture.render(issue, wanted))
    issues.sort(key=lambda issue: int(issue["id"]))
    return 200, {"issues": issues, "issueErrors": errors}


ROUTES = [
    ("GET", re.compile(r"^/rest/api/3/myself$")),
    ("GET", re.compile(r"^/rest/api/3/field$")),
    ("GET", PROJECT_PATH),
    ("POST", re.compile(r"^/rest/api/3/search/jql$")),
    ("POST", re.compile(r"^/rest/api/3/issue/bulkfetch$")),
]


SEARCH_PATH = "/rest/api/3/project/search"
# The one query that a route has: onboarding's project list. Each name once. A value is never
# logged, and any other name is an unknown request.
SEARCH_QUERY = {"startAt", "maxResults", "orderBy", "action"}


def is_known(method, path, query):
    """True only for a route and method that we serve, with no query string (but the project
    search, which has its known names)."""
    if method == "GET" and path == SEARCH_PATH:
        names = [name for name, _ in urllib.parse.parse_qsl(query, keep_blank_values=True)]
        return len(names) == len(set(names)) and set(names) <= SEARCH_QUERY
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


def route(fixture, method, path, body, log, query=""):
    """(status, payload) for a known request."""
    if method == "GET" and path == SEARCH_PATH:
        return project_search(fixture, query)
    if method == "GET" and path == "/rest/api/3/myself":
        return 200, fixture.data["myself"]
    if method == "GET" and path == "/rest/api/3/field":
        return 200, fixture.data["fields"]
    project = PROJECT_PATH.fullmatch(path)
    if method == "GET" and project:
        found = fixture.data["projects"].get(project.group(1))
        if found is None:
            return 404, {"errorMessages": ["No project could be found with key"]}
        return 200, found["full"]
    if method == "POST" and path == "/rest/api/3/search/jql":
        return search(fixture, body, log)
    if method == "POST" and path == "/rest/api/3/issue/bulkfetch":
        return bulk(fixture, body)
    return 404, {"errorMessages": ["unsupported fixture request"]}


def find_rule(rules, method, path):
    for rule in rules:
        if rule.get("match") == f"{method} {path}":
            return rule
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--port-file", required=True)
    parser.add_argument("--fixture", required=True)
    parser.add_argument("--scenario")
    args = parser.parse_args()
    try:
        fixture = Fixture(json.loads(Path(args.fixture).read_text()))
        scenario = json.loads(Path(args.scenario).read_text()) if args.scenario else {}
    except (OSError, ValueError, KeyError) as error:
        raise SystemExit(f"cannot read the fixture or scenario: {error}") from error
    rules = scenario.get("rules", [])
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
            header = self.headers.get("Authorization")
            leak = scenario.get("leak")
            if leak:
                # Only for a scenario that must fail: one deliberate leak.
                email = leak.get("email", fixture.data["auth"]["email"])
                log("mock leak: " + leak_text(leak["form"], fixture.data["auth"]["token"], email))
            rule = find_rule(rules, self.command, path)
            # Unknown requests are logged before anything else, also with a bad
            # token. The log never holds a query value.
            if (rule and rule.get("unknown")) or not is_known(self.command, path, parts.query):
                note = " (with a query string)" if parts.query else ""
                text = f"unknown mock request: {self.command} {path}{note}"
                log(text)
                print(text, file=sys.stderr, flush=True)
                status, payload, bad_json = 404, {"errorMessages": ["unsupported fixture request"]}, False
            else:
                if not authorized(header, fixture.data["auth"]):
                    status, payload = 401, {"errorMessages": ["You are not authenticated"]}
                else:
                    try:
                        body = json.loads(raw) if raw else {}
                    except ValueError:
                        body = None
                    status, payload = route(fixture, self.command, path, body, log, parts.query)
                bad_json = False
                if rule:
                    status = rule.get("status", status)
                    if "status" in rule or "body" in rule:
                        payload = rule.get("body", payload)
                    bad_json = bool(rule.get("bad_json"))
                    if rule.get("delay"):
                        time.sleep(float(rule["delay"]))
            log(f"mock {self.command} {path} {status}")
            if bad_json:
                encoded = b"{this is not json"
            else:
                encoded = json.dumps(resolve_now(payload, datetime.now(UTC))).encode()
            try:
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(encoded)))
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

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    port_file = Path(args.port_file)
    temporary = port_file.with_name(port_file.name + ".tmp")
    temporary.write_text(str(server.server_port))
    temporary.replace(port_file)
    server.serve_forever()


if __name__ == "__main__":
    main()
