#!/usr/bin/env python3
"""Runs a scenario in steps. A scenario's `client.py` starts it, and scripts/e2e/run.sh starts the
client with the mock server's address as the only argument. The steps are in `steps.json` next to
the client:

  {"test": "sync-first.test.tsx"}          run `nsh test` on that file in tests/e2e (the app starts
                                           and ends: a restart)
  {"rules": [...]}                         replace the mock server's rules (POST /__e2e/rules)
  {"mutate": [{"op": "patch", ...}]}       change the mock's data (POST /__e2e/mutate)
  {"shutdown": true}                       stop the mock server, and wait until it is gone

The environment (PROJI_CONFIG_DIR, PROJI_DATA_DIR, JIRA_API_BASE, JIRA_API_TOKEN) is the one the
runner set. The driver never prints it. Standard library only.
"""
import json
import pathlib
import subprocess
import sys
import time
import urllib.error
import urllib.request

base = sys.argv[1]
# `client.py` passes its own folder: `runpy.run_path` sets `sys.argv[0]` to this file, not to the client.
folder = pathlib.Path(globals()["SCENARIO"])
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
    elif step.get("shutdown"):
        try:
            post("/__e2e/shutdown", {})
        except (urllib.error.URLError, OSError):
            pass
        deadline = time.time() + 10
        while True:
            try:
                urllib.request.urlopen(base + "/rest/api/3/myself", timeout=1)
            except urllib.error.HTTPError:
                pass  # still answering
            except (urllib.error.URLError, OSError):
                break  # gone
            if time.time() > deadline:
                print("the mock server did not stop", flush=True)
                sys.exit(1)
            time.sleep(0.2)
    else:
        print(f"unknown step {number}", flush=True)
        sys.exit(2)
