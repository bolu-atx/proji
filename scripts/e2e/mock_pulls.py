"""The Development field (story 6.11): the pull request summary that a search or bulk fetch sends with each issue.

A real site (2026-12-12) listed the field in `GET /rest/api/3/field` with schema custom
`com.atlassian.jira.plugins.jira-development-integration-plugin:devsummarycf`, and sent its value as a STRING, not
JSON: `{pullrequest={dataType=pullrequest, state=DECLINED, stateCount=1}, json={"cachedValue":{...}}}`. A search left
the field out for an issue with no value. This module makes the same string from made-up data.

The field exists only if the fixture's "fields" list has one with that schema. An issue's value is, in this order:
- its "pullSummary": {"count": N, "state": "OPEN" | "MERGED" | "DECLINED" | ..., "open": bool} (Jira's cached
  summary, which may be out of date, so it may differ from the issue's "pullRequests"), "empty" (the text `{}`), or
  "unreadable" (text with no `json=` part);
- else the overall summary of its "pullRequests" list (story 4.6, `mock_devstatus.py`);
- else none: the field is left out, as a real search does.

The value depends only on the issue's data, never on `updated`: a delta sync reads it only when the issue's `updated`
is in the delta's window (see docs/architecture.md, the staleness note of story 6.11)."""

import json

SCHEMA_END = ":devsummarycf"


def field_id(fixture_data):
    """The ID of the Development field in the fixture's field list, or None."""
    for field in fixture_data.get("fields", []):
        if str(field.get("schema", {}).get("custom", "")).endswith(SCHEMA_END):
            return field["id"]
    return None


def overall(pulls):
    """Jira's overall summary of a list of dev-status entries: the count, the most relevant state and whether any is
    open. Open wins, then merged, then declined."""
    states = [str(pull.get("status", "")).upper() for pull in pulls]
    state = next((s for s in ("OPEN", "MERGED", "DECLINED") if s in states), states[0] if states else "OPEN")
    return {"count": len(pulls), "state": state, "open": "OPEN" in states}


def text_of(summary):
    """The field's text for a summary dict, in the string form a real site sent."""
    cached = {
        "cachedValue": {
            "errors": [],
            "summary": {
                "pullrequest": {
                    "overall": {
                        "count": summary["count"],
                        "lastUpdated": "2026-12-01T10:00:00.000+0000",
                        "stateCount": summary["count"],
                        "state": summary["state"],
                        "dataType": "pullrequest",
                        "open": summary["open"],
                    },
                    "byInstanceType": {"made-up-source": {"count": summary["count"], "name": "Made up"}},
                }
            },
        },
        "isStale": True,
    }
    head = f"{{pullrequest={{dataType=pullrequest, state={summary['state']}, stateCount={summary['count']}}}"
    return f"{head}, json={json.dumps(cached, separators=(',', ':'))}}}"


def value(issue):
    """The field's value for one fixture issue, or None to leave the field out."""
    summary = issue.get("pullSummary")
    if summary == "empty":
        return "{}"
    if summary == "unreadable":
        return "{pullrequest={dataType=pullrequest, state=OPEN, stateCount=1}}"
    if isinstance(summary, dict):
        return text_of(summary)
    pulls = issue.get("pullRequests") or []
    return text_of(overall(pulls)) if pulls else None


def add(fixture_data, issue, fields):
    """Adds the Development field to `fields` (an issue's rendered fields) if the site has it and the issue has a
    value."""
    field = field_id(fixture_data)
    if field is None:
        return
    text = value(issue)
    if text is not None:
        fields[field] = text
