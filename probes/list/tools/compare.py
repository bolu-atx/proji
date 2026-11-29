#!/usr/bin/env python3
"""Trial headless commit comparison. Each sample opens a fresh app. It asks for
release mode, then reports the mode the Rust module was really built in.

Usage: tools/compare.py [samples=3] [output=/tmp/proji-compare.json]
Uses test-file mode, not piped-entry mode. Logs and reports are retained beside output.
Commit times exclude pre-commit JS and event delivery, so no fair total is printed.
"""
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
PROBE = ROOT / "probes/list"
COUNT = int(sys.argv[1]) if len(sys.argv) > 1 else 3
OUT = Path(sys.argv[2] if len(sys.argv) > 2 else "/tmp/proji-compare.json").resolve()
if COUNT < 2:
    raise SystemExit("use at least two samples")
ACTIONS = {
    "load": None,
    "move": 'await app.keyboard.press("j");',
    "scroll": 'await app.scroll("id:" + (version === "nsh-tree" ? "tree" : "list"), 360);',
    "close-largest-parent": 'await app.keyboard.press("left");',
    "open-largest-parent": 'await app.keyboard.press("right");',
    "switch-layout": 'await app.keyboard.press("t");',
    "update-100": 'await app.press("id:update-100");',
}
COMMIT = re.compile(r"commit: (\d+) ops, (\d+)µs \(list js (\d+)µs\), (\d+) mount items, (\d+) nodes")
ANSI = re.compile(r"\x1b\[[0-9;]*m")
results = []
logs = []
try:
    fd, name = tempfile.mkstemp(prefix="comparison-", suffix=".test.tsx", dir=PROBE / "bench")
    os.close(fd)
    generated = Path(name)
    for version in ["flat-list", "nsh-tree", "rust-list"]:
        cases = []
        for action, command in ACTIONS.items():
            for sample in range(COUNT):
                setup = 'await app.keyboard.press("left");' if action == "open-largest-parent" else ""
                before = 'console.log("MEASURE_BEGIN");' if command is None else ""
                after_open = '' if command is None else 'console.log("MEASURE_BEGIN");'
                cases.append(f'''test("{action}/{sample}", async () => {{
                  const version = "{version}";
                  {before}
                  const started = performance.now();
                  const app = await open("../App.tsx", {{platform:"macos",width:1280,height:800}});
                  await app.wait(400);
                  {setup}
                  await app.wait(400);
                  {after_open}
                  {command or ""}
                  await app.wait(400);
                  console.log("MEASURE_END " + JSON.stringify({{ action:"{action}", sample:{sample}, release: app.texts().includes("rust release: true"), rows:app.count("role:treeitem"), driverMs:performance.now()-started }}));
                }}, 120000);''')
        generated.write_text('import { open, test } from "nsh/test";\n' + "\n".join(cases))
        env = dict(os.environ, CARGO_NET_OFFLINE="true", PROJI_PROBE_VERSION=version)
        env.pop("PROJI_PROBE_RUN", None)
        env.pop("PROJI_PROBE_DATASET", None)
        run = subprocess.run(["nsh", "test", "--release", "--trace", str(generated)], cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        log_path = OUT.with_suffix(f".{version}.log")
        log_path.write_text(run.stdout)
        logs.append({"version": version, "command": f"nsh test --release --trace {generated}", "exitCode": run.returncode, "log": str(log_path)})
        print(f"{version}: exit {run.returncode}, {log_path}", flush=True)
        if '"release":false' in run.stdout:
            print("WARNING: native Rust is NOT release-built despite --release; no release timing claims.", flush=True)
        if run.returncode:
            print(run.stdout[-10000:])
            raise RuntimeError(f"comparison failed: {version}")
        commits = None
        for raw in run.stdout.splitlines():
            line = ANSI.sub("", raw)
            if "MEASURE_BEGIN" in line:
                commits = []
            found = COMMIT.search(line)
            if found and commits is not None:
                commits.append(tuple(map(int, found.groups())))
            if "MEASURE_END {" in line:
                meta = json.loads(line.split("MEASURE_END ", 1)[1])
                if commits is None or not commits:
                    raise RuntimeError(f"no commits captured for {version}/{meta['action']}")
                results.append({"version":version, **meta, "commits":len(commits), "firstCommitUs":commits[0][1], "totalCommitUs":sum(c[1] for c in commits), "listJsUs":sum(c[2] for c in commits), "mountItems":sum(c[3] for c in commits), "quietNodes":commits[-1][4]})
                commits = None
    summaries = []
    for version in ["flat-list", "nsh-tree", "rust-list"]:
        for action in ACTIONS:
            samples = [r for r in results if r["version"] == version and r["action"] == action]
            if len(samples) != COUNT:
                raise RuntimeError(f"expected {COUNT} samples for {version}/{action}, got {len(samples)}")
            summaries.append({"version":version, "action": "first-load" if action == "load" else action, "samples":COUNT, **{key:{"median":statistics.median(r[key] for r in samples), "slowest":max(r[key] for r in samples)} for key in ["commits","firstCommitUs","totalCommitUs","listJsUs","mountItems","quietNodes","rows"]}})
    report = {"trial":True, "rustRelease":all(r["release"] for r in results), "timing":{
        "commitSource":"nsh-engine-0.7.2/src/lib.rs:3880-4080",
        "includes":"commit loop: queued Rust ref methods (core.apply), Rust row building (core.commit), list JS, layout and mount generation",
        "missing":"Pre-commit JS, synchronous Fixture calls, component tasks and scroll measurement work (nsh-engine lib.rs:3040-3062); JS and event handlers run before commit entry; event delivery, native drawing and display. Some events delivered inside commits are included. Commit sums are not a fair total across versions.",
        "total":"No fair total is printed. driverMs includes setup and explicit quiet waits and is diagnostic only.",
        "queued":"nsh-js-0.7.2/src/components.rs:1369-1403 calls classes.rs:669-708, which pushes Op::Rust. handler excludes Rust command work and cannot compare versions.",
        "load":"first load in a fresh engine per sample; PROJI_PROBE_VERSION chooses the initial version before any issue load. Rust does not load the TSX array.",
        "release":"Requests --release and verifies the module at runtime. NSH 0.7.2 test-file and piped-entry runs observed a dev-profile native module; CLI source is not installed, so the flag propagation defect could not be located. No generated Cargo files were edited.",
    }, "commands":logs, "results":summaries, "rawSamples":results}
    OUT.write_text(json.dumps(report, indent=2) + "\n")
    if not report["rustRelease"]:
        print("WARNING: native Rust is NOT release-built. These are not release timings.")
    print(f"TRIAL ONLY; no ranking or conclusions. {OUT}")
except Exception as error:
    raise SystemExit(str(error))
finally:
    if 'generated' in globals():
        generated.unlink(missing_ok=True)
