"""The search for older done work (story 7.9) of the fake Jira: `mock_jira.py` asks `answer` first.

It answers only EXACTLY what `ext/jira/src/sync/older.rs` sends: the whole JQL, the three fields and
100 issues for each page. A search that starts like it and differs in any part is an UNKNOWN request
(400), so the scenario fails. Any other search is `None`: the other checks decide.
"""
import re
import sys
from datetime import UTC, datetime, timedelta

START = "project in ("
JQL = re.compile(
    r'^project in \((?P<projects>"[A-Za-z][A-Za-z0-9_]*"(?:, "[A-Za-z][A-Za-z0-9_]*")*)\) '
    r"AND parent in \((?P<parents>\d+(?:, \d+)*)\) AND statusCategory = Done "
    r'AND statusCategoryChangedDate < "-(?P<minutes>\d+)m" ORDER BY created ASC, key ASC$'
)
# The issue sync's 90 days, less the one day that both searches cover.
MIN_MINUTES = 89 * 24 * 60
FIELDS = ["parent", "issuetype", "status"]
TOKEN = re.compile(r"^older-(\d+)$")


def refuse(log, note):
    text = f"unknown mock request: POST /rest/api/3/search/jql ({note})"
    log(text)
    print(text, file=sys.stderr, flush=True)
    return 400, {"errorMessages": [note]}


def answer(fixture, body, log, moment, changed_at):
    """(status, reply) for this search, or None if it is another one."""
    jql = body.get("jql") if isinstance(body, dict) else None
    if not isinstance(jql, str) or not jql.startswith(START):
        return None
    found = JQL.match(jql)
    if not found:
        return refuse(log, "unexpected older work JQL")
    projects = [key.strip('"') for key in found["projects"].split(", ")]
    parents = found["parents"].split(", ")
    if any(key not in fixture.data["projects"] for key in projects) or len(parents) > 100:
        return refuse(log, "unexpected older work projects or parents")
    minutes = int(found["minutes"])
    if not MIN_MINUTES <= minutes <= MIN_MINUTES + 24 * 60:
        return refuse(log, "older work window outside the 89 days")
    if body.get("fields") != FIELDS or body.get("maxResults") != 100:
        return refuse(log, "unexpected older work fields or page size")
    if not set(body) <= {"jql", "fields", "maxResults", "nextPageToken"}:
        return refuse(log, "unexpected older work body")
    now = datetime.now(UTC)
    before = now - timedelta(minutes=minutes)
    with fixture.lock:
        selected = [
            issue
            for issue in fixture.issues.values()
            if issue["project"] in projects
            and issue.get("parent") in parents
            and issue["fields"]["status"]["statusCategory"]["key"] == "done"
            and changed_at(issue, now) < before
        ]
        selected.sort(key=lambda issue: (moment(issue["fields"]["created"], now), issue["key"]))
        size = int(fixture.data.get("page_size", 2))
        start = 0
        token = body.get("nextPageToken")
        if token is not None:
            at = TOKEN.fullmatch(str(token))
            if not at or not 0 < int(at.group(1)) < len(selected):
                return refuse(log, "unknown older work page")
            start = int(at.group(1))
        chunk = selected[start : start + size]
        reply = {"issues": [fixture.render(issue, FIELDS, now) for issue in chunk], "isLast": True}
        if start + size < len(selected):
            reply["isLast"] = False
            reply["nextPageToken"] = f"older-{start + size}"
    return 200, reply
