#!/usr/bin/env python3
"""The mock's edit of one issue's parent (story 8.12). Standard library only.

`PUT /rest/api/3/issue/<ID>` carries either one label (`mock_writes_fields.do_labels`) or a parent:
`{"fields":{"parent":{"id":"<ID>"}}}` sets it, and `{"update":{"parent":[{"set":{"none":true}}]}}`
clears it (the Edit issue text of the spec, read 2026-12-12). `do_edit` sends each body to its
handler. Like Jira, as far as this mock knows it, a parent must be an issue of the same project one
level above the issue, and a subtask is never edited here: each of these is a 400 that changes
nothing and that the runner does NOT count as a bad request (Jira itself would say no). A body that
is not one of the two shapes is a bad request, as in the other routes. Real Jira may answer
otherwise; docs/relationships.md says what is not proven.
"""
import mock_writes as w
import mock_writes_fields


def is_parent_body(body):
    """True for a body that names only the parent, in `fields` or in `update`."""
    if not isinstance(body, dict) or len(body) != 1:
        return False
    part = body.get("fields", body.get("update"))
    return isinstance(part, dict) and set(part) == {"parent"}


def level(issue):
    """The `hierarchyLevel` of an issue's type, or None."""
    kind = issue.get("fields", {}).get("issuetype", {})
    value = kind.get("hierarchyLevel")
    return value if isinstance(value, int) else None


def wanted_parent(body):
    """(True, ID or None) for a body that sets or clears the parent, or (False, None)."""
    if "fields" in body:
        parent = body["fields"]["parent"]
        if isinstance(parent, dict) and set(parent) == {"id"} and w.numeric(parent["id"]):
            return True, parent["id"]
        return False, None
    ops = body["update"]["parent"]
    if isinstance(ops, list) and len(ops) == 1 and ops[0] == {"set": {"none": True}}:
        return True, None
    return False, None


def do_parent(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    issue_id = groups.group(1)
    asked = [issue_id]

    def no(status, why):
        return w.refuse(fixture, method, path, "parent", raw, status, why, drop, log, asked)

    def jira_no(why):
        w.record(fixture, method, path, "parent", 400, raw, asked, (), drop)
        return 400, {"errorMessages": [why]}, drop

    if query:
        return no(400, "a query string")
    if not w.numeric(issue_id):
        return no(400, "the issue must be an ID")
    issue = fixture.issues.get(issue_id)
    if issue is None:
        return no(404, "no such issue")
    ok, parent_id = wanted_parent(body)
    if not ok:
        return no(400, "a bad parent operation")
    own = level(issue)
    if own is None or own < 0 or issue["fields"]["issuetype"].get("subtask"):
        return jira_no("a subtask or an issue with no level is not edited here")
    if parent_id is not None:
        parent = fixture.issues.get(parent_id)
        if parent is None:
            return jira_no("no such parent")
        if parent_id == issue_id or level(parent) != own + 1:
            return jira_no("the parent is not one level above the issue")
        if parent.get("project") != issue.get("project"):
            return jira_no("the parent is in another project")
    if not rule.get("apply", True):
        return w.succeed(fixture, method, path, "parent", raw, 204, None, asked, (), drop)
    if parent_id is None:
        issue.pop("parent", None)
    else:
        issue["parent"] = parent_id
    w.touch(issue)
    return w.succeed(fixture, method, path, "parent", raw, 204, None, asked, asked, drop)


def do_edit(fixture, method, path, groups, query, raw, body, rule, log):
    """One edit of one issue: a parent or one label."""
    if is_parent_body(body):
        return do_parent(fixture, method, path, groups, query, raw, body, rule, log)
    return mock_writes_fields.do_labels(fixture, method, path, groups, query, raw, body, rule, log)
