#!/usr/bin/env python3
"""Unit tests for the mock Jira's write routes (scripts/e2e/mock_writes.py).

These call the mock's own functions, with no server, no app and no Jira: a second, fast layer
next to the end-to-end scenarios. Standard library only. They are NOT in scripts/verify.sh:
the app sends no write before story 8.1, so nothing here has been run. The fixture is made-up
data; the token is fake.

    python3 scripts/e2e/mock_writes_test.py       (from the repository root, or any folder)
"""
import json
import pathlib
import sys
import unittest
from typing import Any

# Running this file as a script or through unittest does not put its folder on sys.path.
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
# Keep the imports below from writing a __pycache__ folder into the repository.
sys.dont_write_bytecode = True

import mock_jira  # noqa: E402  (it needs the path above)
import mock_writes  # noqa: E402

HERE = pathlib.Path(__file__).resolve().parent
FIXTURE = HERE / "fixtures" / "jira-writes.json"


def fixture() -> mock_jira.Fixture:
    return mock_jira.Fixture(json.loads(FIXTURE.read_text()))


def send(
    found: mock_jira.Fixture,
    method: str,
    path: str,
    body: Any = None,
    rule: Any = None,
    query: str = "",
) -> tuple[int, Any, bool, list[str]]:
    raw = json.dumps(body).encode() if body is not None else b""
    logs: list[str] = []
    status, payload, drop = mock_writes.answer(
        found, method, path, query, raw, body, rule or {}, logs.append
    )
    return status, payload, drop, logs


def doc(text):
    return {
        "type": "doc",
        "version": 1,
        "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}],
    }


class RoutesOffByDefault(unittest.TestCase):
    def test_a_fixture_without_writes_has_no_write_routes(self):
        # The mock only asks mock_writes when the fixture turns the routes on. `answer` also
        # refuses, so a wrong call path still cannot write.
        plain = mock_jira.Fixture(json.loads((HERE / "fixtures" / "jira-multi.json").read_text()))
        self.assertFalse(mock_writes.enabled(plain.data))
        self.assertFalse(
            mock_jira.is_known("POST", "/rest/api/3/issue/101/transitions", "", writes=False)
        )
        self.assertTrue(
            mock_jira.is_known("POST", "/rest/api/3/issue/9001/transitions", "", writes=True)
        )
        for method, path in (
            ("POST", "/rest/api/3/issue/101/transitions"),
            ("PUT", "/rest/api/3/issue/101/assignee"),
            ("POST", "/rest/api/3/issue/101/comment"),
            ("POST", "/rest/agile/1.0/sprint/61/issue"),
            ("POST", "/rest/agile/1.0/backlog/issue"),
            ("POST", "/rest/agile/1.0/backlog/21/issue"),
            ("POST", "/rest/agile/1.0/board/21/issue"),
            ("PUT", "/rest/agile/1.0/issue/rank"),
            ("PUT", "/rest/api/3/issue/101"),
        ):
            status, _, _, logs = send(plain, method, path, {"issues": ["101"]})
            self.assertEqual(status, 404, f"{method} {path}")
            self.assertEqual(logs, [], "a disabled route is refused before anything is logged")
        self.assertEqual(mock_writes.records(plain), [], "nothing was recorded")

    def test_a_query_string_on_a_write_is_refused_and_logged(self):
        found = fixture()
        status, _, _, logs = send(
            found, "POST", "/rest/api/3/issue/9001/transitions", {"transition": {"id": "11"}}, query="x=1"
        )
        self.assertEqual(status, 400)
        self.assertEqual(len(logs), 1)
        self.assertTrue(logs[0].startswith("unknown mock request:"))
        self.assertEqual(found.issues["9001"]["fields"]["status"]["id"], "1")
        self.assertFalse(mock_writes.records(found)[0]["applied"])


class Transitions(unittest.TestCase):
    def test_a_change_that_needs_no_fields_changes_the_status_and_updated(self):
        found = fixture()
        status, _, _, logs = send(
            found, "POST", "/rest/api/3/issue/9001/transitions", {"transition": {"id": "11"}}
        )
        self.assertEqual((status, logs), (204, []))
        issue = found.issues["9001"]
        self.assertEqual(issue["fields"]["status"]["id"], "3")
        self.assertEqual(issue["fields"]["status"]["statusCategory"]["key"], "indeterminate")
        self.assertEqual(issue["fields"]["updated"][:2], "20", "a fixed time, not @now")
        self.assertEqual(issue["changed"], issue["fields"]["updated"])
        entry = mock_writes.records(found)[0]
        self.assertTrue(entry["applied"])
        self.assertEqual(entry["applied_issues"], ["9001"])
        self.assertEqual(entry["kind"], "transition")

    def test_changes_that_need_fields_or_are_unavailable_are_refused(self):
        for change, why in (("21", "needs fields"), ("31", "not available"), ("41", "needs fields")):
            found = fixture()
            status, _, _, logs = send(
                found, "POST", "/rest/api/3/issue/9001/transitions", {"transition": {"id": change}}
            )
            self.assertEqual(status, 400, f"change {change}")
            self.assertEqual(len(logs), 1, why)
            self.assertEqual(found.issues["9001"]["fields"]["status"]["id"], "1")
            self.assertFalse(mock_writes.records(found)[0]["applied"])

    def test_a_key_or_an_unknown_change_is_refused(self):
        found = fixture()
        status, _, _, logs = send(
            found, "POST", "/rest/api/3/issue/APP-1/transitions", {"transition": {"id": "11"}}
        )
        self.assertEqual((status, len(logs)), (400, 1))
        status, _, _, logs = send(
            found, "POST", "/rest/api/3/issue/9001/transitions", {"transition": {"id": "9999"}}
        )
        self.assertEqual((status, len(logs)), (400, 1))
        status, _, _, logs = send(
            found, "POST", "/rest/api/3/issue/9001/transitions", {"transition": {"id": "start"}}
        )
        self.assertEqual((status, len(logs)), (400, 1))

    def test_unknown_body_keys_are_refused(self):
        found = fixture()
        status, _, _, logs = send(
            found,
            "POST",
            "/rest/api/3/issue/9001/transitions",
            {"transition": {"id": "11"}, "fields": {"summary": "x"}},
        )
        self.assertEqual((status, len(logs)), (400, 1))

    def test_an_issue_can_hold_its_own_transitions(self):
        found = fixture()
        found.issues["9001"]["transitions"] = [
            {
                "id": "51",
                "name": "Only this one",
                "isAvailable": True,
                "hasScreen": False,
                "to": {"id": "5", "name": "Done", "statusCategory": {"key": "done"}},
                "fields": {},
            }
        ]
        status, _, _, _ = send(
            found, "POST", "/rest/api/3/issue/9001/transitions", {"transition": {"id": "51"}}
        )
        self.assertEqual(status, 204)
        self.assertEqual(found.issues["9001"]["fields"]["status"]["id"], "5")


class Labels(unittest.TestCase):
    PATH = "/rest/api/3/issue/9001"

    def op(self, found, kind, label, rule=None):
        return send(found, "PUT", self.PATH, {"update": {"labels": [{kind: label}]}}, rule)

    def test_one_add_and_one_remove_change_only_that_label(self):
        found = fixture()
        found.issues["9001"]["fields"]["labels"] = ["kept"]
        self.assertEqual(self.op(found, "add", "mine")[0], 204)
        self.assertEqual(self.op(found, "add", "mine")[0], 204)
        self.assertEqual(found.issues["9001"]["fields"]["labels"], ["kept", "mine"])
        self.assertEqual(self.op(found, "remove", "kept")[0], 204)
        self.assertEqual(found.issues["9001"]["fields"]["labels"], ["mine"])
        self.assertEqual([entry["kind"] for entry in mock_writes.records(found)], ["labels"] * 3)

    def test_a_list_a_bad_label_and_an_unknown_issue_are_refused(self):
        found = fixture()
        before = list(found.issues["9001"]["fields"].get("labels", []))
        for body in (
            {"fields": {"labels": ["a"]}},
            {"update": {"labels": [{"add": "a"}, {"add": "b"}]}},
            {"update": {"labels": [{"set": ["a"]}]}},
            {"update": {"labels": [{"add": "two words"}]}},
            {"update": {"labels": [{"add": "a" * 256}]}},
            {"update": {"labels": [{"add": ""}]}},
            {"update": {"labels": []}},
        ):
            status, _, _, logs = send(found, "PUT", self.PATH, body)
            self.assertEqual((status, len(logs)), (400, 1), body)
        status, _, _, _ = send(
            found, "PUT", "/rest/api/3/issue/9999", {"update": {"labels": [{"add": "a"}]}}
        )
        self.assertEqual(status, 404)
        self.assertEqual(found.issues["9001"]["fields"].get("labels", []), before)

    def test_apply_false_changes_nothing_and_drop_still_applies(self):
        found = fixture()
        status, _, _, _ = self.op(found, "add", "no", {"apply": False, "status": 503})
        self.assertNotIn("no", found.issues["9001"]["fields"].get("labels", []))
        _, _, drop, _ = self.op(found, "add", "yes", {"drop": True})
        self.assertTrue(drop)
        self.assertIn("yes", found.issues["9001"]["fields"]["labels"])


class Parents(unittest.TestCase):
    """Story 8.12: set, move and clear a parent, and the refusals that Jira itself would give."""

    PATH = "/rest/api/3/issue/9001"

    def test_set_move_and_clear_change_only_the_parent(self):
        found = fixture()
        labels = list(found.issues["9001"]["fields"].get("labels", []))
        for parent in ("9101", "9102"):
            status, _, _, logs = send(found, "PUT", self.PATH, {"fields": {"parent": {"id": parent}}})
            self.assertEqual((status, logs), (204, []))
            self.assertEqual(found.issues["9001"]["parent"], parent)
        clear = {"update": {"parent": [{"set": {"none": True}}]}}
        self.assertEqual(send(found, "PUT", self.PATH, clear)[0], 204)
        self.assertNotIn("parent", found.issues["9001"])
        self.assertEqual(found.issues["9001"]["fields"].get("labels", []), labels)
        self.assertEqual([entry["kind"] for entry in mock_writes.records(found)], ["parent"] * 3)

    def test_a_wrong_level_another_project_or_a_subtask_is_a_plain_no(self):
        found = fixture()
        other = json.loads(json.dumps(found.issues["9102"]))
        other.update({"id": "9201", "key": "OPS-1", "project": "OPS"})
        found.issues["9201"] = other
        sub = json.loads(json.dumps(found.issues["9002"]))
        sub["fields"]["issuetype"].update({"hierarchyLevel": -1, "subtask": True})
        found.issues["9002"] = sub
        for path, parent in ((self.PATH, "9003"), (self.PATH, "9001"), (self.PATH, "9201"), ("/rest/api/3/issue/9002", "9101")):
            status, _, _, logs = send(found, "PUT", path, {"fields": {"parent": {"id": parent}}})
            # Jira would say no to each of these: not a bad request of the app.
            self.assertEqual((status, logs), (400, []), (path, parent))
        self.assertNotIn("parent", found.issues["9001"])
        status, _, _, logs = send(found, "PUT", "/rest/api/3/issue/9999", {"fields": {"parent": {"id": "9101"}}})
        self.assertEqual(status, 404)

    def test_a_bad_body_is_a_bad_request_and_apply_false_changes_nothing(self):
        found = fixture()
        for body in (
            {"fields": {"parent": {"key": "APP-101"}}},
            {"fields": {"parent": {"id": "APP-101"}}},
            {"update": {"parent": [{"set": None}]}},
            {"update": {"parent": [{"set": {"none": True}}, {"set": {"none": True}}]}},
        ):
            status, _, _, logs = send(found, "PUT", self.PATH, body)
            self.assertEqual((status, len(logs)), (400, 1), body)
        send(found, "PUT", self.PATH, {"fields": {"parent": {"id": "9101"}}}, {"apply": False, "status": 503})
        self.assertNotIn("parent", found.issues["9001"])


class Assignee(unittest.TestCase):
    def test_set_and_clear(self):
        found = fixture()
        self.assertEqual(
            send(found, "PUT", "/rest/api/3/issue/9001/assignee", {"accountId": "acc-sam-0004"})[0],
            204,
        )
        self.assertEqual(found.issues["9001"]["fields"]["assignee"]["accountId"], "acc-sam-0004")
        self.assertEqual(
            send(found, "PUT", "/rest/api/3/issue/9001/assignee", {"accountId": None})[0],
            204,
        )
        self.assertIsNone(found.issues["9001"]["fields"]["assignee"])
        self.assertEqual(len(mock_writes.records(found)), 2)

    def test_shortcuts_unknown_people_and_an_unknown_issue_are_refused(self):
        found = fixture()
        for account in ("-1", "Ada Lovelace", "acc-nobody"):
            status, _, _, logs = send(
                found, "PUT", "/rest/api/3/issue/9001/assignee", {"accountId": account}
            )
            self.assertEqual((status, len(logs)), (400, 1), account)
        status, _, _, _ = send(
            found, "PUT", "/rest/api/3/issue/9002/assignee", {"accountId": "acc-sam-0004"}
        )
        self.assertEqual(status, 204)
        status, _, _, logs = send(
            found, "PUT", "/rest/api/3/issue/9999/assignee", {"accountId": "acc-sam-0004"}
        )
        self.assertEqual(status, 404)

    def test_a_name_is_not_a_body_key(self):
        found = fixture()
        status, _, _, logs = send(
            found, "PUT", "/rest/api/3/issue/9001/assignee", {"name": "Ada Lovelace"}
        )
        self.assertEqual((status, len(logs)), (400, 1))


class Comments(unittest.TestCase):
    def test_the_same_comment_twice_makes_two_comments_and_keeps_no_text(self):
        found = fixture()
        body = {"body": doc("a private wording 123")}
        first = send(found, "POST", "/rest/api/3/issue/9001/comment", body)
        second = send(found, "POST", "/rest/api/3/issue/9001/comment", body)
        self.assertEqual((first[0], second[0]), (201, 201))
        self.assertNotEqual(first[1]["id"], second[1]["id"])
        comments = found.issues["9001"]["comments"]
        self.assertEqual(len(comments), 4)
        self.assertEqual([item["id"] for item in comments[-2:]], ["6001", "6002"])
        self.assertEqual(comments[-1]["author"]["accountId"], "acc-e2e-0001")
        self.assertEqual(found.issues["9001"]["fields"]["updated"][:2], "20", "a fixed time, not @now")
        # The record holds only the body's length and SHA-256: no text, email or token.
        shown = json.dumps(mock_writes.records(found))
        self.assertNotIn("a private wording 123", shown)
        self.assertNotIn("ada@example.test", shown)
        self.assertNotIn("FAKE-proji", shown)
        self.assertIn("body_sha256", shown)

    def test_empty_text_an_unknown_key_and_a_bad_document_are_refused(self):
        found = fixture()
        for body in (
            {"body": doc("   ")},
            {"body": doc("x"), "visibility": {"type": "role"}},
            {"body": {"type": "text", "version": 1, "content": []}},
            {"body": doc("x" * 30_001)},
        ):
            status, _, _, logs = send(found, "POST", "/rest/api/3/issue/9001/comment", body)
            self.assertEqual((status, len(logs)), (400, 1))
        self.assertEqual(len(found.issues["9001"]["comments"]), 2)

    def test_the_comment_page_shows_the_new_comment(self):
        found = fixture()
        added = send(found, "POST", "/rest/api/3/issue/9001/comment", {"body": doc("new one")})[1]
        status, page = mock_jira.route(
            found,
            "GET",
            "/rest/api/3/issue/9001/comment",
            None,
            lambda text: None,
            None,
            "startAt=0&maxResults=100&orderBy=created",
        )
        self.assertEqual(status, 200)
        self.assertEqual(page["total"], 3)
        self.assertEqual(page["comments"][-1]["id"], added["id"])


class SprintAndBacklog(unittest.TestCase):
    def test_move_to_a_sprint_from_the_backlog(self):
        found = fixture()
        status, _, _, logs = send(
            found, "POST", "/rest/agile/1.0/sprint/61/issue", {"issues": ["9004", "9005"]}
        )
        self.assertEqual((status, logs), (204, []))
        board = found.data["boards"]["items"][0]
        sprint = board["sprints"][0]
        self.assertEqual(sprint["issues"], ["9001", "9002", "9004", "9005"])
        self.assertEqual(board["backlog"], [])
        self.assertEqual(board["issues"].count("9004"), 1)
        self.assertEqual(board["issues"].count("9005"), 1)
        self.assertEqual(found.issues["9004"]["fields"]["updated"][:2], "20", "a fixed time, not @now")

    def test_move_to_the_backlog_without_a_board(self):
        found = fixture()
        status, _, _, _ = send(found, "POST", "/rest/agile/1.0/backlog/issue", {"issues": ["9001", "9003"]})
        self.assertEqual(status, 204)
        board = found.data["boards"]["items"][0]
        self.assertNotIn("9001", board["sprints"][0]["issues"])
        self.assertNotIn("9003", board["sprints"][1]["issues"])
        self.assertEqual(board["backlog"], ["9004", "9005", "9001", "9003"])
        self.assertIn("9001", board["issues"])

    def test_move_to_one_boards_backlog(self):
        found = fixture()
        status, _, _, _ = send(
            found, "POST", "/rest/agile/1.0/backlog/21/issue", {"issues": ["9003"]}
        )
        self.assertEqual(status, 204)
        board = found.data["boards"]["items"][0]
        self.assertNotIn("9003", board["sprints"][1]["issues"])
        self.assertEqual(board["backlog"], ["9004", "9005", "9003"])

    def two_boards(self):
        """Board 21 holds 9001. Board 22 holds only 9007, in its sprint 71."""
        found = fixture()
        found.data["boards"]["items"].append(
            {"id": 22, "issues": ["9007"], "backlog": [], "sprints": [{"id": 71, "issues": ["9007"]}]}
        )
        return found, found.data["boards"]["items"]

    def test_the_backlog_gives_each_board_only_its_own_issues(self):
        found, (first, second) = self.two_boards()
        send(found, "POST", "/rest/agile/1.0/backlog/issue", {"issues": ["9001", "9007"]})
        self.assertIn("9001", first["backlog"])
        self.assertNotIn("9007", first["backlog"])
        self.assertEqual(second["backlog"], ["9007"])

    def test_one_boards_backlog_takes_the_issue_out_of_another_boards_sprint(self):
        found, (first, second) = self.two_boards()
        send(found, "POST", "/rest/agile/1.0/backlog/21/issue", {"issues": ["9007"]})
        self.assertIn("9007", first["backlog"])
        self.assertEqual(second["sprints"][0]["issues"], [])

    def test_the_time_of_a_write_does_not_move_on_with_each_reply(self):
        found = fixture()
        send(found, "PUT", "/rest/api/3/issue/9001/assignee", {"accountId": None})
        updated = found.issues["9001"]["fields"]["updated"]
        later = mock_jira.datetime.now(mock_jira.UTC) + mock_jira.timedelta(days=1)
        self.assertEqual(mock_jira.resolve_now(updated, later), updated)

    def test_move_onto_a_board_adds_it_and_its_backlog_place(self):
        found = fixture()
        status, _, _, _ = send(
            found, "POST", "/rest/agile/1.0/board/21/issue", {"issues": ["9007"]}
        )
        self.assertEqual(status, 204)
        board = found.data["boards"]["items"][0]
        self.assertIn("9007", board["issues"])
        self.assertIn("9007", board["backlog"])

    def test_a_rank_anchor_places_the_issues(self):
        found = fixture()
        status, _, _, _ = send(
            found,
            "POST",
            "/rest/agile/1.0/sprint/61/issue",
            {"issues": ["9004"], "rankBeforeIssue": "9001"},
        )
        self.assertEqual(status, 204)
        self.assertEqual(found.data["boards"]["items"][0]["sprints"][0]["issues"][0], "9004")

    def test_rank_reorders_the_lists_that_hold_the_anchor(self):
        found = fixture()
        status, _, _, _ = send(
            found, "PUT", "/rest/agile/1.0/issue/rank", {"issues": ["9003"], "rankBeforeIssue": "9001"}
        )
        self.assertEqual(status, 204)
        board = found.data["boards"]["items"][0]
        self.assertEqual(board["issues"][:3], ["9003", "9001", "9002"])
        self.assertEqual(board["sprints"][1]["issues"], ["9003"], "another list keeps its order")

    def test_an_unknown_board_or_sprint_is_a_404_and_is_recorded(self):
        found = fixture()
        for path in ("/rest/agile/1.0/sprint/999/issue", "/rest/agile/1.0/backlog/999/issue", "/rest/agile/1.0/board/999/issue"):
            status, _, _, logs = send(found, "POST", path, {"issues": ["9001"]})
            self.assertEqual((status, logs), (404, []), path)
        self.assertEqual(len(mock_writes.records(found)), 3)
        self.assertFalse(any(entry["applied"] for entry in mock_writes.records(found)))


class BatchRefusals(unittest.TestCase):
    def test_too_many_repeated_and_bad_issue_lists_are_refused(self):
        found = fixture()
        many = [str(10_000 + number) for number in range(51)]
        for issues in (many, [], ["9001", "9001"], ["APP-1"], ["9999"]):
            status, _, _, logs = send(
                found, "POST", "/rest/agile/1.0/backlog/issue", {"issues": issues}
            )
            self.assertEqual((status, len(logs)), (400, 1), issues[:3])
        self.assertEqual(found.data["boards"]["items"][0]["backlog"], ["9004", "9005"])

    def test_two_anchors_or_none_are_refused(self):
        found = fixture()
        status, _, _, logs = send(
            found,
            "PUT",
            "/rest/agile/1.0/issue/rank",
            {"issues": ["9001"], "rankBeforeIssue": "9002", "rankAfterIssue": "9003"},
        )
        self.assertEqual((status, len(logs)), (400, 1))
        status, _, _, logs = send(found, "PUT", "/rest/agile/1.0/issue/rank", {"issues": ["9001"]})
        self.assertEqual((status, len(logs)), (400, 1))
        status, _, _, logs = send(
            found,
            "POST",
            "/rest/agile/1.0/board/21/issue",
            {"issues": ["9007"], "rankBeforeIssue": "APP-1"},
        )
        self.assertEqual((status, len(logs)), (400, 1))

    def test_a_partial_rule_applies_only_the_200_entries(self):
        found = fixture()
        rule = {"partial": {"9004": 200, "9005": 400}}
        status, payload, drop, _ = send(
            found, "POST", "/rest/agile/1.0/sprint/61/issue", {"issues": ["9004", "9005"]}, rule
        )
        self.assertEqual((status, drop), (207, False))
        self.assertEqual(
            [(entry["issueId"], entry["status"]) for entry in payload["entries"]],
            [(9004, 200), (9005, 400)],
        )
        board = found.data["boards"]["items"][0]
        self.assertIn("9004", board["sprints"][0]["issues"])
        self.assertNotIn("9005", board["sprints"][0]["issues"])
        entry = mock_writes.records(found)[0]
        self.assertTrue(entry["applied"])
        self.assertEqual(entry["applied_issues"], ["9004"])


class Rules(unittest.TestCase):
    def test_apply_false_validates_but_changes_nothing(self):
        found = fixture()
        status, _, drop, _ = send(
            found,
            "POST",
            "/rest/api/3/issue/9001/transitions",
            {"transition": {"id": "11"}},
            {"apply": False},
        )
        self.assertEqual((status, drop), (204, False))
        self.assertEqual(found.issues["9001"]["fields"]["status"]["id"], "1")
        self.assertFalse(mock_writes.records(found)[0]["applied"])

    def test_drop_changes_first_then_closes(self):
        found = fixture()
        status, _, drop, _ = send(
            found,
            "POST",
            "/rest/api/3/issue/9001/transitions",
            {"transition": {"id": "11"}},
            {"drop": True},
        )
        self.assertTrue(drop)
        self.assertEqual(found.issues["9001"]["fields"]["status"]["id"], "3")
        self.assertTrue(mock_writes.records(found)[0]["dropped"])

    def test_drop_without_apply_changes_nothing(self):
        found = fixture()
        _, _, drop, _ = send(
            found,
            "POST",
            "/rest/api/3/issue/9001/comment",
            {"body": doc("hello")},
            {"drop": True, "apply": False},
        )
        self.assertTrue(drop)
        self.assertEqual(len(found.issues["9001"]["comments"]), 2)
        self.assertFalse(mock_writes.records(found)[0]["applied"])


class TheRecord(unittest.TestCase):
    def test_every_write_is_recorded_once_in_order_without_secrets(self):
        found = fixture()
        send(found, "POST", "/rest/api/3/issue/9001/comment", {"body": doc("first")})
        send(found, "POST", "/rest/api/3/issue/9001/comment", {"body": doc("second")})
        send(found, "PUT", "/rest/api/3/issue/9001/assignee", {"accountId": "acc-ada-0002"})
        written = mock_writes.records(found)
        self.assertEqual([entry["seq"] for entry in written], [1, 2, 3])
        self.assertEqual([entry["method"] for entry in written], ["POST", "POST", "PUT"])
        self.assertEqual(written[0]["body_len"], len(json.dumps({"body": doc("first")}).encode()))
        self.assertRegex(written[0]["body_sha256"], r"^[0-9a-f]{64}$")
        self.assertIsInstance(written[0]["at"], str)
        shown = json.dumps(written)
        for secret in ("Authorization", "FAKE-proji", "e2e@example.test", "first"):
            self.assertNotIn(secret, shown)

    def test_a_refused_write_is_still_recorded(self):
        found = fixture()
        send(found, "POST", "/rest/api/3/issue/9001/transitions", {"transition": {"id": "21"}})
        written = mock_writes.records(found)
        self.assertEqual(len(written), 1)
        self.assertFalse(written[0]["applied"])


class Reads(unittest.TestCase):
    def test_transitions_carry_the_fields_expand(self):
        found = fixture()
        status, payload, _, logs = send(
            found, "GET", "/rest/api/3/issue/9001/transitions", query="expand=transitions.fields"
        )
        self.assertEqual((status, logs), (200, []))
        self.assertEqual(len(payload["transitions"]), 4)
        for change in payload["transitions"]:
            self.assertIn("fields", change)
            self.assertIsInstance(change["to"], dict)
        by_id = {change["id"]: change for change in payload["transitions"]}
        self.assertTrue(by_id["11"]["isAvailable"])
        self.assertFalse(by_id["31"]["isAvailable"])

    def test_a_wrong_transitions_query_is_refused_and_logged(self):
        found = fixture()
        for query in ("", "expand=transitions", "expand=transitions.fields&transitionId=11"):
            status, _, _, logs = send(
                found, "GET", "/rest/api/3/issue/9001/transitions", query=query
            )
            self.assertEqual((status, len(logs)), (400, 1), query)

    def test_assignable_people_filter_by_name_and_page(self):
        found = fixture()
        query = "issueId=9001&query=ada&maxResults=50&startAt=0"
        status, payload, _, logs = send(
            found, "GET", "/rest/api/3/user/assignable/search", query=query
        )
        self.assertEqual((status, logs), (200, []))
        self.assertEqual(len(payload), 2)
        self.assertEqual(payload[0]["accountId"], "acc-ada-0002")
        self.assertFalse(payload[1]["active"], "the inactive twin is kept, flagged")
        status, payload, _, _ = send(
            found, "GET", "/rest/api/3/user/assignable/search", query=query.replace("startAt=0", "startAt=1")
        )
        self.assertEqual([person["accountId"] for person in payload], ["acc-ada-0003"])
        status, payload, _, _ = send(
            found,
            "GET",
            "/rest/api/3/user/assignable/search",
            query="issueId=9001&query=nadia&maxResults=50&startAt=0",
        )
        self.assertEqual(payload, [{"displayName": "Nadia No-Id", "active": True, "emailAddress": "noid@example.test"}])
        self.assertNotIn("accountId", payload[0])

    def test_bad_assignable_queries_are_refused(self):
        found = fixture()
        for query in (
            "",
            "issueId=9001&query=ada&maxResults=50",
            "issueId=9001&query=ada&maxResults=51&startAt=0",
            "issueId=9001&query=ada&maxResults=50&startAt=-1",
            "issueId=APP-1&query=ada&maxResults=50&startAt=0",
            "issueId=9001&query=ada&maxResults=50&startAt=0&query=ada",
        ):
            status, _, _, logs = send(
                found, "GET", "/rest/api/3/user/assignable/search", query=query
            )
            self.assertEqual((status, len(logs)), (400, 1), query)


if __name__ == "__main__":
    unittest.main()
