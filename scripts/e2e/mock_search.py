#!/usr/bin/env python3
"""The remote text search of the mock Jira (stories 6.1 and 6.2). Standard library only.

`mock_jira.py` asks `answer` first for `POST /rest/api/3/search/jql`; a body that is not a text
search gives None, and the sync's own search (in `mock_jira.py`) answers it. `context` gives the
`when` values of a scenario rule for the same request.

The JQL must be EXACTLY what `ext/jira/src/remote_search/jql.rs` prepares (`prepare`, lines 186 to
201), and nothing else. Either of these two, and no other spacing or order:

    project IN ("APP", "OPS") AND text ~ "..." ORDER BY updated DESC, key DESC
    project IN ("APP", "OPS") AND (key = "APP-2" OR text ~ "...") ORDER BY updated DESC, key DESC

The projects are the ones that the app prepared, each quoted by `search::quote`. The text has two
escaping layers (`jql::escape_text`, then `search::quote`); both are undone here, in reverse, before
matching. Any other JQL is not a text search: `mock_jira.py` logs it as an unknown request, as it did
before this file existed.

What a search answers:
- It searches only the projects of the JQL. A project, or a `key = "..."` key, that the fixture does
  not have answers 400, as Jira does (`remote_search.rs` explains the app's 400 rule). That 400 is
  not logged as an unknown request: it is a real answer, and a scenario may ask for it.
- An issue matches when the summary has every word of the text, ignoring case. A word is a run of
  letters and digits, so `rate-limit` is the words `rate` and `limit`. A `key = "X"` clause also
  matches that key, when it is in the searched projects.
- The order is `updated` (newest first), then the key (highest number first). `updated` and the
  other times are resolved by `mock_jira.moment`, which the caller passes in.
- A page holds `search_page_size` issues (else the fixture's `page_size`, else the request's own
  maximum). A token binds one page to one JQL: it holds a digest of the JQL and the page number, so
  a token of another JQL fails, and a sync's `page-N` token can never be sent here (nor the other
  way around: the sync's search only accepts `page-N`).
- Scenario rules work as on every route (`status`, `body`, `delay`, `bad_json`, `times`, `headers`,
  `when` with `page`) and `after_page` (insert, patch, remove) changes the data once, after a page.
- Nothing is hidden or shown out of date: `search_hidden` and `search_stale` are the sync's search
  (an old saved copy), not a live text search, so this search reads the fixture as it is.
"""
import hashlib
import json
import re
import sys
from datetime import UTC, datetime

# One JQL string literal: `"` ends it and `\` escapes the next character (`search::quote`).
STRING = r'"(?:[^"\\]|\\.)*"'
TEXT_JQL = re.compile(
    rf"^project IN \((?P<projects>{STRING}(?:, {STRING})*)\) "
    rf"AND text ~ (?P<text>{STRING}) ORDER BY updated DESC, key DESC$"
)
KEY_JQL = re.compile(
    rf"^project IN \((?P<projects>{STRING}(?:, {STRING})*)\) "
    rf"AND \(key = (?P<key>{STRING}) OR text ~ (?P<text>{STRING})\) "
    rf"ORDER BY updated DESC, key DESC$"
)
# The body of one text search (`remote_search::request_body`, line 428): the prepared JQL, the
# field names of `issue::request_fields(None)` in their order, and `PAGE_SIZE` (line 37). A page
# token is there only from the second page on.
FIELDS = (
    "summary", "status", "issuetype", "parent", "issuelinks", "duedate", "project",
    "labels", "assignee", "reporter", "created", "updated", "priority", "fixVersions",
)
PAGE_SIZE = 50
BODY_NAMES = frozenset({"jql", "fields", "maxResults", "nextPageToken"})
# A page token: the digest of the JQL it belongs to, then the page (from 2). A sync's `page-2`
# token does not match, and another JQL fails the digest.
TOKEN = re.compile(r"^find-([0-9a-f]{16})-(\d+)$")


def undo(quoted):
    """The text of one JQL string literal, with `\\` and `"` undone (`search::quote` in reverse).
    One backslash escapes the next character, the same in both layers below."""
    out = []
    at = 0
    while at < len(quoted):
        if quoted[at] == "\\" and at + 1 < len(quoted):
            out.append(quoted[at + 1])
            at += 2
            continue
        out.append(quoted[at])
        at += 1
    return "".join(out)


def text_of(literal):
    """The text of one `text ~` literal: the JQL layer, then the text layer, undone."""
    return undo(undo(literal[1:-1]))


def projects_of(scope):
    """The project keys of a `project IN (...)` part, unescaped."""
    return [undo(item[1:-1]) for item in re.findall(STRING, scope)]


def words(text):
    """The words of a text: runs of letters and digits, lower case (so `rate-limit` is two)."""
    return re.findall(r"[^\W_]+", text.lower(), re.UNICODE)


def matches(text, summary):
    """True if every word of the text is a word of the summary, ignoring case."""
    have = set(words(summary))
    return all(word in have for word in words(text))


def key_number(key):
    """The number at the end of an issue key: APP-142 is 142."""
    found = re.search(r"(\d+)$", key)
    return int(found.group(1)) if found else 0


def digest(jql):
    """The digest that binds a page token to one JQL."""
    return hashlib.sha256(jql.encode()).hexdigest()[:16]


def page_size(fixture):
    """How many issues one page holds: the fixture's size for a text search, else the sync's."""
    return max(1, int(fixture.data.get("search_page_size", fixture.data.get("page_size", PAGE_SIZE))))


def body_ok(body):
    """True only for the body that the app makes: no other name, the 14 fields in their order, the
    page size, and a page token only as a string."""
    if set(body) - BODY_NAMES:
        return False
    if body.get("fields") != list(FIELDS) or body.get("maxResults") != PAGE_SIZE:
        return False
    token = body.get("nextPageToken")
    return token is None or isinstance(token, str)


def unknown(log, note):
    """Logs a body that a text search cannot have, and the reply."""
    text = f"unknown mock request: POST /rest/api/3/search/jql ({note})"
    log(text)
    print(text, file=sys.stderr, flush=True)
    return 400, {"errorMessages": [note]}


def answer(fixture, body, log, moment, after_page, rule=None):
    """(status, payload) for a text search, or None when the request is not one (the sync's JQL,
    or a body that is not an object: `mock_jira.search` answers those). `after_page` is
    `mock_jira.after_page`: the same rule as for a sync's pages."""
    if not isinstance(body, dict):
        return None
    jql = str(body.get("jql", ""))
    found = KEY_JQL.match(jql) or TEXT_JQL.match(jql)
    if found is None:
        return None
    if not body_ok(body):
        return unknown(log, "unexpected text-search body")
    projects = projects_of(found.group("projects"))
    if any(key not in fixture.data["projects"] for key in projects):
        # Jira answers 400 for a project that does not exist, and so does a filter on one.
        return 400, {"errorMessages": ["No project could be found with key"]}
    key = found.groupdict().get("key")
    wanted = undo(key[1:-1]) if key is not None else None
    text = text_of(found.group("text"))
    now = datetime.now(UTC)
    with fixture.lock:
        by_key = fixture.by_key
        if wanted is not None and wanted not in by_key:
            # The app's 400 rule: a key that Jira does not have. The app then tries the text alone.
            return 400, {"errorMessages": [f"Issue does not exist or you do not have permission to see it: {wanted}"]}
        selected = [
            issue
            for issue in fixture.issues.values()
            if issue["project"] in projects and matches(text, issue["fields"].get("summary", ""))
        ]
        named = by_key.get(wanted) if wanted is not None else None
        if named is not None and named["project"] in projects and named not in selected:
            selected.append(named)
        selected.sort(
            key=lambda issue: (moment(issue["fields"]["updated"], now), key_number(issue["key"]), issue["key"]),
            reverse=True,
        )
        size = page_size(fixture)
        start = 0
        token = body.get("nextPageToken")
        if token is not None:
            page = TOKEN.fullmatch(str(token))
            if page is None or page.group(1) != digest(jql) or int(page.group(2)) < 2:
                return 400, {"errorMessages": ["unknown nextPageToken"]}
            start = (int(page.group(2)) - 1) * size
            if start >= len(selected):
                return 400, {"errorMessages": ["unknown nextPageToken"]}
        chunk = selected[start : start + size]
        reply: dict[str, object] = {
            "issues": [fixture.render(issue, body["fields"], now) for issue in chunk]
        }
        if start + size < len(selected):
            reply["nextPageToken"] = f"find-{digest(jql)}-{start // size + 2}"
            reply["isLast"] = False
        else:
            reply["isLast"] = True
        after_page(fixture, rule)
    return 200, reply


def context(raw):
    """The `when` values of a scenario rule for a text search: its page, from 1. It names no single
    project (the JQL lists a set of them). None for any other request."""
    try:
        body = json.loads(raw) if raw else {}
    except ValueError:
        return None
    if not isinstance(body, dict):
        return None
    jql = str(body.get("jql", ""))
    if KEY_JQL.match(jql) is None and TEXT_JQL.match(jql) is None:
        return None
    token = body.get("nextPageToken")
    page = TOKEN.fullmatch(str(token)) if token else None
    if page is not None and page.group(1) == digest(jql):
        return {"page": int(page.group(2))}
    return {"page": 1}
