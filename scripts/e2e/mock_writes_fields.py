#!/usr/bin/env python3
"""The mock's writes of one field of one issue: the assignee and one label. Standard library only.

`mock_writes.py` imports this file and calls these handlers (its module text has the rules). They
use its helpers through the module, at call time, so the two imports can go round.
"""
import mock_writes as w

MAX_LABEL = 255


def do_assignee(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    issue_id = groups.group(1)
    asked = [issue_id]
    if query:
        return w.refuse(fixture, method, path, "assignee", raw, 400, "a query string", drop, log, asked)
    if not w.numeric(issue_id):
        return w.refuse(fixture, method, path, "assignee", raw, 400, "the issue must be an ID", drop, log, asked)
    issue = fixture.issues.get(issue_id)
    if issue is None:
        return w.refuse(fixture, method, path, "assignee", raw, 404, "no such issue", drop, log, asked)
    if not isinstance(body, dict) or set(body) != {"accountId"}:
        return w.refuse(fixture, method, path, "assignee", raw, 400, "unexpected body", drop, log, asked)
    value = body["accountId"]
    if value is None:
        person = None
    elif not w.account_ok(value) or value == "-1":
        return w.refuse(fixture, method, path, "assignee", raw, 400, "the assignee must be an account ID", drop, log, asked)
    else:
        person = w.find_person(fixture, value)
        if person is None:
            return w.refuse(fixture, method, path, "assignee", raw, 400, "no such person", drop, log, asked)
    if not rule.get("apply", True):
        return w.succeed(fixture, method, path, "assignee", raw, 204, None, asked, (), drop)
    issue["fields"]["assignee"] = person
    w.touch(issue)
    return w.succeed(fixture, method, path, "assignee", raw, 204, None, asked, asked, drop)


def label_ok(value):
    """A label that Jira takes: some text with no whitespace, at most 255 UTF-16 units."""
    return (
        isinstance(value, str)
        and bool(value)
        and not any(c.isspace() or not c.isprintable() for c in value)
        and len(value.encode("utf-16-le")) // 2 <= MAX_LABEL
    )


def do_labels(fixture, method, path, groups, query, raw, body, rule, log):
    drop = bool(rule.get("drop"))
    issue_id = groups.group(1)
    asked = [issue_id]

    def no(status, why):
        return w.refuse(fixture, method, path, "labels", raw, status, why, drop, log, asked)

    if query:
        return no(400, "a query string")
    if not w.numeric(issue_id):
        return no(400, "the issue must be an ID")
    issue = fixture.issues.get(issue_id)
    if issue is None:
        return no(404, "no such issue")
    update = body.get("update") if isinstance(body, dict) and set(body) == {"update"} else None
    ops = update.get("labels") if isinstance(update, dict) and set(update) == {"labels"} else None
    if not isinstance(ops, list) or len(ops) != 1 or not isinstance(ops[0], dict):
        return no(400, "unexpected body")
    if set(ops[0]) == {"add"} and label_ok(ops[0]["add"]):
        add, label = True, ops[0]["add"]
    elif set(ops[0]) == {"remove"} and isinstance(ops[0]["remove"], str) and ops[0]["remove"]:
        add, label = False, ops[0]["remove"]
    else:
        return no(400, "a bad label operation")
    if not rule.get("apply", True):
        return w.succeed(fixture, method, path, "labels", raw, 204, None, asked, (), drop)
    labels = [old for old in issue["fields"].get("labels", []) if old != label]
    issue["fields"]["labels"] = labels + [label] if add else labels
    w.touch(issue)
    return w.succeed(fixture, method, path, "labels", raw, 204, None, asked, asked, drop)
