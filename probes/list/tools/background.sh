#!/usr/bin/env bash
# Runs the story 1.2 background measurements in the packaged probe app and prints a summary. It
# opens a real window and quits by itself when it has written the file. Run it alone on the Mac.
#
#   nsh package --target macos probes/list -o "$out_dir"       # once; release build
#   probes/list/tools/background.sh "$out_dir/<name>.app" results.json background [runs]
#   PROJI_SOAK_SECONDS=600 probes/list/tools/background.sh "$out_dir/<name>.app" soak.json soak
#
# `background` measures the Rust store and the TSX actions with updates on and off (`runs` samples,
# default 30). `soak` runs the app with background updates, moving, scrolling and layout changes
# for PROJI_SOAK_SECONDS seconds (default 600), at PROJI_BATCH_INTERVAL ms (default 250) and
# PROJI_BATCH_SIZE issues per batch (default 100). It fails if TSX's final issues differ from the
# database, if no change event arrived, if the last event is not for the final revision, or if any
# read or save error happened, even one that cleared later. Speed has no pass or fail limit.
set -euo pipefail

app="${1:?usage: background.sh <packaged .app> <results.json> <background|soak> [runs]}"
out="${2:?usage: background.sh <packaged .app> <results.json> <background|soak> [runs]}"
kind="${3:?usage: background.sh <packaged .app> <results.json> <background|soak> [runs]}"
runs="${4:-30}"
case "$kind" in background | soak) ;; *) echo "error: kind must be background or soak" >&2; exit 1 ;; esac

plist="$app/Contents/Info.plist"
exe="$app/Contents/MacOS/$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$plist")"
[ -x "$exe" ] || { echo "error: no executable at $exe" >&2; exit 1; }

rm -f "$out" "$out.error"
PROJI_PROBE_RUN="$kind" PROJI_PROBE_OUT="$out" PROJI_PROBE_RUNS="$runs" "$exe" &
pid=$!
# Wait for the file, the soak time plus 15 minutes at most.
limit=$(( ${PROJI_SOAK_SECONDS:-600} + 900 ))
for _ in $(seq 1 "$limit"); do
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
m = report["machine"]
print(f"{m['model']}, {m['chip']}, macOS {m['osVersion']}, rust release: {m['rustRelease']}")
if not m["rustRelease"]:
    print("WARNING: native Rust is debug-built; these are not release timings.")

def line(name, s):
    print(f"  {name:<22} n={s['n']:<4} median={s['medianMs']:.3f} ms  slowest={s['slowestMs']:.3f} ms")

if report["kind"] == "soak":
    s = report["soak"]
    mem = s["memory"]
    print(f"soak {s['seconds']:.0f} s, {s['batches']} batches, {s['batchesPerSecond']:.2f}/s")
    print(f"database revision {s['databaseRevision']}, TSX shows {s['shownRevision']}, exact issues: {s['exactIssues']}")
    print(f"memory MB: first {mem[0]['bytes']/1e6:.1f}, last {mem[-1]['bytes']/1e6:.1f}, peak {max(x['bytes'] for x in mem)/1e6:.1f}")
    print(f"change events: {s['events'] and len(s['events'])}, last event revision {s['lastEventRevision']}")
    print(f"read errors: {s['readErrors']}, failed saves: {s['failedSaves']}")
    print(f"anchor corrections: {s['anchorCorrections']}, skipped: {s['anchorSkipped']}")
    print(f"folder deleted: {s['folderDeleted']}, listeners left: {s['listeners']}")
else:
    for name, s in report["backend"].items():
        if isinstance(s, dict):
            line(name, s)
        else:
            print(f"  {name:<22} n={len(s)} events combined per delivery: max={max(s) if s else '-'}")
    for r in report["actions"]:
        print(f"updates {'on' if r['updates'] else 'off'}, {r['view']}")
        line("build+order tree", r["model"]["buildAndOrderTree"])
        for name, parts in r["scenarios"].items():
            line(name + " handler", parts["handler"])
print("The 'timing' section of the file says what each time leaves out.")
PY
