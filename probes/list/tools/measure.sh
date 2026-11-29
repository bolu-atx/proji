#!/usr/bin/env bash
# Runs the scripted measurement in the packaged probe app, waits for its results file, and prints a
# table. Run it alone on the Mac: other builds and agents change the numbers. It opens a real
# window, which is the point: the app draws in it while it measures. Leave the Mac alone until it
# ends. The app quits by itself when it has written the file.
#
#   nsh package --target macos probes/list -o "$out_dir"       # once; build in release
#   probes/list/tools/measure.sh "$out_dir/<name>.app" results.json [runs] [filter]
#
# `runs` is the number of measured samples to ask for in each scenario (default 30); `key-repeat`
# takes at least 60, and the results file and the table show requested and real counts. `filter` is `all`
# (default) or a comma-separated list of parts of `view/scenario` names, such as `status/,key-repeat`.
# What a sample measures, and what it leaves out, is in the file's `timing` section. A run cannot
# prove a target: it shows `over target` (a real failure) or `not proven`.
set -euo pipefail

app="${1:?usage: measure.sh <packaged .app> <results.json> [runs] [filter]}"
out="${2:?usage: measure.sh <packaged .app> <results.json> [runs] [filter]}"
runs="${3:-30}"
filter="${4:-all}"

plist="$app/Contents/Info.plist"
exe_name="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$plist")"
exe="$app/Contents/MacOS/$exe_name"
[ -x "$exe" ] || { echo "error: no executable at $exe" >&2; exit 1; }

rm -f "$out" "$out.error"
PROJI_PROBE_RUN="$filter" PROJI_PROBE_OUT="$out" PROJI_PROBE_RUNS="$runs" "$exe" &
pid=$!

# A full run takes a few minutes. Give up after 30 minutes.
for _ in $(seq 1 1800); do
  if [ -e "$out" ] || [ -e "$out.error" ] || ! kill -0 "$pid" 2>/dev/null; then break; fi
  sleep 1
done
if kill -0 "$pid" 2>/dev/null; then
  sleep 2
  kill "$pid" 2>/dev/null || true
fi
wait "$pid" 2>/dev/null || true

if [ -e "$out.error" ]; then
  echo "error: the run failed: $(cat "$out.error")" >&2
  exit 1
fi
[ -e "$out" ] || { echo "error: the app wrote no results file" >&2; exit 1; }

python3 -I - "$out" <<'PY'
import json, sys

report = json.load(open(sys.argv[1]))
machine = report["machine"]
print(f"{machine['model']}, {machine['chip']}, macOS {machine['osVersion']}, rust release: {machine['rustRelease']}")
if not machine["rustRelease"]:
    print("WARNING: native Rust is debug-built; these are not release timings.")
print(report["timing"].get("rustCommands", ""))
print(f"{report['issueCount']} issues, window {report['window']}, {report['runs']} samples requested for each scenario")
print("PARTIAL TIMES: none of them reaches the pixels or includes key delivery. 'handler' is never longer than")
print("the real time, so it alone can show a failure. The others can be shorter or longer. There is no pass.")
print(f"{'view':<10} {'scenario':<26} {'req/real':>8} {'handler med/max':>17} {'1st cb med/max':>16} {'2nd cb med':>10} {'reveal med':>10} {'target':>6}  verdict")
for r in report["results"]:
    if r.get("frameGaps"):
        s = r["frameGaps"]
        print(f"{r['view']:<10} {r['scenario']:<26} frame gaps (info): n={s['n']} median={s['medianMs']:.2f} slowest={s['slowestMs']:.2f}")
        continue
    if "handler" not in r:
        print(f"{r['view']:<10} {r['scenario']:<26} skipped: {r.get('skipped')}")
        continue
    target = r["targetMs"] if r["targetMs"] is not None else "-"
    h, f, n, a = r["handler"], r["firstCallback"], r["secondCallback"], r["afterReveal"]
    print(f"{r['view']:<10} {r['scenario']:<26} {r['requestedSamples']:>3}/{r['samples']:<4} {h['medianMs']:>8.2f}/{h['slowestMs']:<8.2f} {f['medianMs']:>7.2f}/{f['slowestMs']:<8.2f} {n['medianMs']:>10.2f} {a['medianMs']:>10.2f} {target:>6}  {r['verdict']}")
print("overall:", report["overall"], "(over target = guidance exceeded; not proven = nothing shown, NOT a pass)")
PY
