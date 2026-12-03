"""The development panel's routes (story 4.6): Jira's undocumented dev-status reads, in the shape a real site gave on
2026-12-03 (bolu-atx/proji#125).

- `GET /rest/dev-status/latest/issue/summary?issueId=<ID>`: the count of the issue's `pullRequests` (a list in the
  fixture's issue, as Jira's entries) under the one source of the GitHub for Jira app.
- `GET /rest/dev-status/latest/issue/detail?issueId=<ID>&applicationType=<source>&dataType=pullrequest`: the entries.
  No `applicationType` answers 500 and another source an empty list, as the real site does.

Only these query names, each once. Any other is an unknown request."""

import urllib.parse

SOURCE = "oAuth-com.github.integration.production"
SUMMARY_PATH = "/rest/dev-status/latest/issue/summary"
DETAIL_PATH = "/rest/dev-status/latest/issue/detail"
SUMMARY_QUERY = {"issueId"}
DETAIL_QUERY = {"issueId", "applicationType", "dataType"}


def names(query):
    return [name for name, _ in urllib.parse.parse_qsl(query, keep_blank_values=True)]


def is_route(method, path, query):
    """True only for a dev-status route with known query names, each once, and an issue ID."""
    if method != "GET" or path not in (SUMMARY_PATH, DETAIL_PATH):
        return False
    listed = names(query)
    allowed = SUMMARY_QUERY if path == SUMMARY_PATH else DETAIL_QUERY
    return len(listed) == len(set(listed)) and set(listed) <= allowed and "issueId" in listed


def answer(fixture, path, query):
    """(status, payload) for a dev-status route."""
    values = dict(urllib.parse.parse_qsl(query, keep_blank_values=True))
    with fixture.lock:
        issue = fixture.issues.get(values.get("issueId", ""))
        pulls = [] if issue is None else list(issue.get("pullRequests", []))
    if path == SUMMARY_PATH:
        by = {SOURCE: {"count": len(pulls), "name": "GitHub"}} if pulls else {}
        overall = {"count": len(pulls), "lastUpdated": None, "stateCount": len(pulls), "state": "OPEN", "open": True, "dataType": "pullrequest"}
        return 200, {"errors": [], "configErrors": [], "summary": {"pullrequest": {"overall": overall, "byInstanceType": by}}}
    if "applicationType" not in values:
        return 500, {"errorMessages": ["no application type"]}
    if values["applicationType"] != SOURCE or values.get("dataType") != "pullrequest":
        return 200, {"errors": [], "detail": []}
    instance = {"type": SOURCE, "typeName": "GitHub", "name": "GitHub", "singleInstance": True}
    return 200, {"errors": [], "detail": [{"branches": [], "pullRequests": pulls, "repositories": [], "_instance": instance}]}
