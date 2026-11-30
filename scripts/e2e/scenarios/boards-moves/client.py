#!/usr/bin/env python3
"""The driver of the `boards-moves` scenario (story 8.4): one Planning move and one Sprint column move. It runs the steps in
`steps.json` like `scripts/e2e/sync_driver.py` (`test`, `rules`, `mutate`, `shutdown`) and adds one step:

  {"expectWrites": {"rank": 1, "transition": 1}}   GET /__e2e/writes and check that the mock got exactly this many
                                                  writes of each kind (and no other kind).

So the scenario proves that the rank request and the column's status change each arrived exactly once.
`scripts/e2e/run.sh` starts it with the mock server's address as the only argument. Standard library only. NONE OF THIS HAS BEEN RUN.
"""
import collections
import json
import pathlib
import subprocess
import sys
import urllib.error
import urllib.request

base = sys.argv[1]
folder = pathlib.Path(sys.argv[0]).resolve().parent
repo = folder.parents[3]
steps = json.loads((folder / "steps.json").read_text())


def post(path, body):
    request = urllib.request.Request(
        base + path,
        data=json.dumps(body).encode(),
        method="POST",
        headers={"Content-Type": "application/json"},
    )
    urllib.request.urlopen(request, timeout=10).read()


def writes():
    """The kinds of the writes that reached the mock, counted. The record never holds a body, a name or a token."""
    with urllib.request.urlopen(base + "/__e2e/writes", timeout=10) as answer:
        found = json.loads(answer.read())["writes"]
    return collections.Counter(entry["kind"] for entry in found)


for number, step in enumerate(steps, 1):
    print(f"--- step {number}: {sorted(step)[0]}", flush=True)
    if "test" in step:
        done = subprocess.run(["nsh", "test", step["test"]], cwd=repo / "tests" / "e2e")
        if done.returncode != 0:
            print(f"step {number} failed: nsh test {step['test']} exited with {done.returncode}", flush=True)
            sys.exit(done.returncode)
    elif "rules" in step:
        post("/__e2e/rules", {"rules": step["rules"]})
    elif "mutate" in step:
        post("/__e2e/mutate", {"ops": step["mutate"]})
    elif "expectWrites" in step:
        got = dict(writes())
        want = step["expectWrites"]
        if got != want:
            print(f"step {number} failed: the mock got these writes {got}, expected {want}", flush=True)
            sys.exit(1)
    elif step.get("shutdown"):
        try:
            post("/__e2e/shutdown", {})
        except (urllib.error.URLError, OSError):
            pass
    else:
        print(f"unknown step {number}", flush=True)
        sys.exit(2)
