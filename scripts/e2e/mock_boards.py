#!/usr/bin/env python3
"""The board, sprint and board-issue routes of the mock Jira (story 7.1). Standard library only.

`mock_jira.py` imports this file and owns no board route of its own. It asks `is_route` whether a
request belongs here (before the sign-in check, so an unknown one is still caught), `answer` for the
reply, `rule_context` for the `when` values of a scenario rule, and `mutate` for the extra
`/__e2e/mutate` ops.

Routes and their query names. Each name may appear at most once, and every required name must be
there: the app sends all of them (`ext/jira/src/boards.rs`, `ext/jira/src/boards/issues.rs`).

| Route | Query names |
| --- | --- |
| `GET /rest/agile/1.0/board` | projectKeyOrId and startAt and maxResults |
| `GET /rest/agile/1.0/board/<boardId>/configuration` | none |
| `GET /rest/agile/1.0/board/<boardId>/sprint` | state and startAt and maxResults |
| `GET /rest/software/1.0/board/<boardId>/issue` | fields and maxResults, then nextPageToken |
| `GET /rest/software/1.0/board/<boardId>/sprint/<sprintId>/issue` | fields and maxResults, then nextPageToken |
| `GET /rest/software/1.0/board/<boardId>/backlog` | fields and maxResults, then nextPageToken |

The deprecated `/rest/agile/1.0/` issue lists (`.../board/<id>/issue`, `.../sprint/<id>/issue` and
`.../backlog`) are NOT routes: they are unknown paths, like any other, and the runner fails the
scenario over them. Reply shapes follow the public spec read on 2026-11-29
(`handover/session3/reference/jira-spec/boards-extract.json`).

The fixture (optional). Without a `"boards"` object every one of these routes answers 404, like a
site without Jira Software, so a fixture that has none is unaffected:

    "boards": {
      "board_page_size": 2,     # optional; boards per agile page (default 50)
      "sprint_page_size": 2,    # optional; sprints per agile page (default 50)
      "issue_page_size": 2,     # optional; issues per software page (default 100)
      "items": [
        {"id": 11, "name": "Apollo", "type": "scrum",
         "location": {"projectId": 10001, "projectKey": "APP", "projectName": "App Platform"},
         "columnConfig": {"constraintType": "issueCount", "columns": [
             {"name": "To Do", "statuses": [{"id": "1"}]},
             {"name": "Doing", "statuses": [], "min": 1, "max": 2}]},
         "estimation": {"type": "field",
                        "field": {"fieldId": "customfield_10002", "displayName": "Story points"}},
         "ranking": {"rankCustomFieldId": 10020},
         "issues": ["8002", "8003"],           # the board's issue list, in rank order
         "backlog": ["8003"],                  # the board's backlog, in rank order
         "sprints": [
           {"id": 42, "name": "Sprint 8", "state": "active", "position": 1,
            "startDate": "@now-6d", "endDate": "@now+4d", "goal": "Ship it",
            "issues": ["8002"]}]},              # the sprint's issues, in rank order
        ...]}

The board, config and sprint entries are served as the spec shapes them: the board list holds id,
name, type and location; the configuration holds id, name and the column, estimation, ranking,
location and filter parts the fixture gives; a sprint holds id, name, state, the dates and goal it
gives, and originBoardId (the board's id unless the fixture names one). Dates may use the fixture's
`@now-3d` times, resolved when the reply is sent.

Paging. Boards and sprints page with `startAt`; issue lists page with `nextPageToken`, which holds
the offset of the next page and a digest of the list and its query, so a token is only valid for
the same list, the same `fields` and the same `maxResults`. A page is the fixture's page size or the
requested `maxResults`, whichever is smaller. Because a token holds an offset, an issue list that
changes between pages gives the duplicate and the miss that a real one gives.

Scenario rules work on these routes like on the others (`status`, `times`, `headers` for
`Retry-After`, `delay`, `bad_json`, `unknown`), and `when` may name `board`, `sprint` and `page`.
`after_page` belongs to the search route: a board's data changes between pages with a `mutate` op
between two requests (`board_order`), which is what a scenario's steps do.

Sprints come in Jira's order: state (closed, active, future), then the fixture's `position`, the
backlog position. The `state` query filters them and takes any of `active`, `future` and `closed`,
comma separated, each once.

`/__e2e/mutate` ops of this file: `{"op": "board_order", "board": 11, "issues": ["8003", "8002"]}`,
`{"op": "sprint_membership", "board": 11, "sprint": 42, "issues": [...]}` and
`{"op": "sprint_state", "board": 11, "sprint": 42, "state": "future"}`. They check that the board,
the sprint and every issue exist, and answer an error text otherwise, like the ops in `mock_jira.py`.
"""
import hashlib
import re
import urllib.parse
from datetime import UTC, datetime

BOARD_LIST = re.compile(r"^/rest/agile/1.0/board$")
BOARD_CONFIG = re.compile(r"^/rest/agile/1.0/board/(\d+)/configuration$")
BOARD_SPRINTS = re.compile(r"^/rest/agile/1.0/board/(\d+)/sprint$")
BOARD_ISSUES = re.compile(r"^/rest/software/1.0/board/(\d+)/issue$")
SPRINT_ISSUES = re.compile(r"^/rest/software/1.0/board/(\d+)/sprint/(\d+)/issue$")
BOARD_BACKLOG = re.compile(r"^/rest/software/1.0/board/(\d+)/backlog$")

# The exact query names of each route: (path, kind, required, optional). The app sends the
# required ones on every request.
ROUTES = (
    (BOARD_LIST, "boards", {"projectKeyOrId", "startAt", "maxResults"}, frozenset()),
    (BOARD_CONFIG, "config", frozenset(), frozenset()),
    (BOARD_SPRINTS, "sprints", {"state", "startAt", "maxResults"}, frozenset()),
    (BOARD_ISSUES, "board-issues", {"fields", "maxResults"}, {"nextPageToken"}),
    (SPRINT_ISSUES, "sprint-issues", {"fields", "maxResults"}, {"nextPageToken"}),
    (BOARD_BACKLOG, "backlog", {"fields", "maxResults"}, {"nextPageToken"}),
)

# Jira orders sprints by state, in this order (the spec: "first by state (i.e. closed, active,
# future) then by their position in the backlog").
SPRINT_STATES = ("closed", "active", "future")
STATE_RANK = {state: rank for rank, state in enumerate(SPRINT_STATES)}
# The most a page holds when the fixture sets no size: the app's own maximum in that request.
DEFAULT_PAGE_SIZE = {"board": 50, "sprint": 50, "issue": 100}
# An issue list's token: the offset of the next page and the digest of the list and its query.
TOKEN = re.compile(r"^at(\d+):([0-9a-f]{16})$")
MUTATE_OPS = frozenset({"board_order", "sprint_membership", "sprint_state"})


def whole(text):
    """A whole, non-negative number, or None."""
    if not text or not text.isdigit():
        return None
    return int(text)


def match(method, path, query):
    """(kind, path parts, query values) of a known board route, or None.

    A route with a query name it does not take, a repeated name or a missing required name is
    None, so `mock_jira.py` logs it as an unknown request, as it does for the other routes.
    """
    if method != "GET":
        return None
    pairs = urllib.parse.parse_qsl(query, keep_blank_values=True)
    names = [name for name, _ in pairs]
    for pattern, kind, required, optional in ROUTES:
        found = pattern.fullmatch(path)
        if found is None:
            continue
        if len(names) != len(set(names)) or not required <= set(names) <= required | optional:
            return None
        return kind, found, dict(pairs)
    return None


def is_route(method, path, query):
    """True only for a board route with its exact query names."""
    return match(method, path, query) is not None


def page_size(section, kind):
    """How many entries one page holds: the fixture's size for that list, if it sets one."""
    if section is None:
        return DEFAULT_PAGE_SIZE[kind]
    return max(1, int(section.get(f"{kind}_page_size", DEFAULT_PAGE_SIZE[kind])))


def section_of(data):
    """The fixture's boards, or None: a fixture without them has no Jira Software."""
    section = data.get("boards")
    if not isinstance(section, dict) or not isinstance(section.get("items"), list):
        return None
    return section


def find_board(section, board_id):
    for board in section["items"]:
        if str(board.get("id")) == board_id:
            return board
    return None


def find_sprint(board, sprint_id):
    for sprint in board.get("sprints", []):
        if str(sprint.get("id")) == sprint_id:
            return sprint
    return None


def located_in(board, project):
    """True if the board's location names this project, by key or by ID."""
    location = board.get("location")
    if not isinstance(location, dict):
        return False
    for key in ("projectKey", "projectId"):
        found = location.get(key)
        if found is not None and str(found) == project:
            return True
    return False


def board_entry(board):
    """One board as the board list holds it."""
    entry = {"id": board.get("id"), "name": board.get("name"), "type": board.get("type")}
    if "location" in board:
        entry["location"] = board["location"]
    return entry


def config_reply(board):
    """One board's configuration. A part the fixture leaves out stays out."""
    reply = {"id": board.get("id"), "name": board.get("name")}
    for key in ("columnConfig", "estimation", "ranking", "location", "filter"):
        if key in board:
            reply[key] = board[key]
    return reply


def sprint_entry(sprint, board_id):
    """One sprint as the sprint list holds it. A date or goal the fixture leaves out stays out:
    absent is not null."""
    entry = {"id": sprint.get("id"), "name": sprint.get("name"), "state": sprint.get("state")}
    for key in ("startDate", "endDate", "completeDate", "goal"):
        if key in sprint:
            entry[key] = sprint[key]
    entry["originBoardId"] = sprint.get("originBoardId", board_id)
    return entry


def jira_order(sprints):
    """Jira's sprint order: state (closed, active, future), then the backlog position."""
    return sorted(
        sprints,
        key=lambda sprint: (
            STATE_RANK.get(sprint.get("state"), len(SPRINT_STATES)),
            sprint.get("position", 0),
            str(sprint.get("id")),
        ),
    )


def chosen_states(value):
    """The states of a `state=active,future` query, or None if one is not a sprint state."""
    wanted = value.split(",")
    if len(set(wanted)) != len(wanted) or any(state not in STATE_RANK for state in wanted):
        return None
    return set(wanted)


def agile_page(entries, start, size):
    """One startAt page: the values, where they start, the total and whether it is the last."""
    return {
        "values": entries[start : start + size],
        "startAt": start,
        "maxResults": size,
        "total": len(entries),
        "isLast": start + size >= len(entries),
    }


def token_bound(key, values):
    """The digest that binds a token to one list and one query."""
    text = "|".join((key, values["fields"], values["maxResults"]))
    return hashlib.sha256(text.encode()).hexdigest()[:16]


def board_page(section, values):
    """`GET /rest/agile/1.0/board`: the boards of one project, in the fixture's order."""
    start = whole(values["startAt"])
    asked = whole(values["maxResults"])
    if start is None or not asked:
        return 400, {"errorMessages": ["bad paging"]}
    project = values["projectKeyOrId"]
    selected = [board for board in section["items"] if located_in(board, project)]
    size = min(asked, page_size(section, "board"))
    return 200, agile_page([board_entry(board) for board in selected], start, size)


def sprint_page(section, board, values):
    """`GET /rest/agile/1.0/board/<id>/sprint`: the board's sprints in those states, in Jira's
    order."""
    if board.get("sprints_status"):
        # A fixture board that answers its sprint request with this status (a guess for a board without sprints).
        return board["sprints_status"], {"errorMessages": ["This board does not have sprints"]}
    states = chosen_states(values["state"])
    if states is None:
        return 400, {"errorMessages": ["bad sprint state"]}
    start = whole(values["startAt"])
    asked = whole(values["maxResults"])
    if start is None or not asked:
        return 400, {"errorMessages": ["bad paging"]}
    listed = [sprint for sprint in board.get("sprints", []) if sprint.get("state") in states]
    entries = [sprint_entry(sprint, board.get("id")) for sprint in jira_order(listed)]
    size = min(asked, page_size(section, "sprint"))
    return 200, agile_page(entries, start, size)


def issue_page(fixture, section, key, issue_ids, values):
    """One nextPageToken page of an issue list, in the list's order, with the requested fields."""
    asked = whole(values["maxResults"])
    if not asked:
        return 400, {"errorMessages": ["bad paging"]}
    size = min(asked, page_size(section, "issue"))
    fields = [name for name in values["fields"].split(",") if name]
    bound = token_bound(key, values)
    start = 0
    token = values.get("nextPageToken")
    if token is not None:
        found = TOKEN.fullmatch(token)
        if found is None or found.group(2) != bound:
            return 400, {"errorMessages": ["unknown nextPageToken"]}
        start = int(found.group(1))
        if start < 1 or start >= len(issue_ids):
            return 400, {"errorMessages": ["unknown nextPageToken"]}
    chunk = issue_ids[start : start + size]
    now = datetime.now(UTC)
    with fixture.lock:
        issues = [
            fixture.render(fixture.issues[item], fields, now)
            for item in chunk
            if item in fixture.issues
        ]
    reply: dict[str, object] = {
        "isLast": start + size >= len(issue_ids),
        "issues": issues,
    }
    if not reply["isLast"]:
        # The spec leaves the token out of the last page, and a page that promises more needs one.
        reply["nextPageToken"] = f"at{start + size}:{bound}"
    return 200, reply


def answer(fixture, path, query):
    """(status, payload) for a request that `is_route` accepted."""
    found = match("GET", path, query)
    if found is None:
        return 404, {"errorMessages": ["unsupported fixture request"]}
    kind, parts, values = found
    section = section_of(fixture.data)
    if section is None:
        # No "boards" in the fixture: a site without Jira Software, or without a licence.
        return 404, {"errorMessages": ["boards are not available"]}
    if kind == "boards":
        return board_page(section, values)
    board = find_board(section, parts.group(1))
    if board is None:
        return 404, {"errorMessages": ["board does not exist or you cannot view it"]}
    if kind == "config":
        return 200, config_reply(board)
    if kind == "sprints":
        return sprint_page(section, board, values)
    if kind == "board-issues":
        key = f"board/{parts.group(1)}"
        return issue_page(fixture, section, key, board.get("issues", []), values)
    if kind == "backlog":
        key = f"backlog/{parts.group(1)}"
        return issue_page(fixture, section, key, board.get("backlog", []), values)
    sprint = find_sprint(board, parts.group(2))
    if sprint is None:
        return 404, {"errorMessages": ["sprint does not exist or you cannot view it"]}
    key = f"sprint/{parts.group(1)}/{parts.group(2)}"
    return issue_page(fixture, section, key, sprint.get("issues", []), values)


def rule_context(data, path, query):
    """The `when` values of a scenario rule for a board request: `board`, `sprint` and `page`,
    where the route has them. None for any other path, so such a rule never matches it."""
    found = match("GET", path, query)
    if found is None:
        return None
    kind, parts, values = found
    section = section_of(data)
    if kind == "boards":
        return {"page": (whole(values["startAt"]) or 0) // page_size(section, "board") + 1}
    context = {"board": int(parts.group(1))}
    if kind == "config":
        context["page"] = 1
        return context
    if kind == "sprints":
        context["page"] = (whole(values["startAt"]) or 0) // page_size(section, "sprint") + 1
        return context
    if kind == "sprint-issues":
        context["sprint"] = int(parts.group(2))
    start = 0
    token = values.get("nextPageToken")
    if token:
        found_token = TOKEN.fullmatch(token)
        if found_token:
            start = int(found_token.group(1))
    context["page"] = start // page_size(section, "issue") + 1
    return context


def known_issues(fixture, ids):
    """None if `ids` is a list of the fixture's issue IDs, or the error text."""
    if not isinstance(ids, list) or not all(isinstance(item, str) for item in ids):
        return "no such issue"
    if any(item not in fixture.issues for item in ids):
        return "no such issue"
    return None


def mutate(fixture, op):
    """A board order, sprint membership or sprint state change. Returns an error text or None.

    `board_order` between two pages of a board list is what makes an issue appear twice and
    another one be missed: the list is read by offset, like a real one."""
    section = section_of(fixture.data)
    if section is None:
        return "no boards"
    kind = op.get("op")
    board = find_board(section, str(op.get("board")))
    if board is None:
        return "no such board"
    if kind == "board_order":
        problem = known_issues(fixture, op.get("issues"))
        if problem:
            return problem
        board["issues"] = list(op["issues"])
        return None
    sprint = find_sprint(board, str(op.get("sprint")))
    if sprint is None:
        return "no such sprint"
    if kind == "sprint_membership":
        problem = known_issues(fixture, op.get("issues"))
        if problem:
            return problem
        sprint["issues"] = list(op["issues"])
        return None
    if kind == "sprint_state":
        if op.get("state") not in STATE_RANK:
            return "unknown sprint state"
        sprint["state"] = op["state"]
        return None
    return "unknown op"
