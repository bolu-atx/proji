#!/usr/bin/env bash
# A check for the coordinator. It is NOT part of the gate (it needs minutes and an
# interrupt). It proves that run.sh, when it is interrupted in the middle of a slow
# scenario, stops its own processes (the mock server, `nsh test` with its whole group,
# and the watchdog) and nothing else.
#
#   scripts/e2e/check-interrupt.sh [TERM|INT|HUP]      (default TERM)
#
# It starts a bystander process of its own (`sleep`), runs
# scripts/e2e/must-fail/slow with run.sh, waits until `nsh test` runs, sends the signal
# to the runner's process ID only, and then checks, by process ID:
#   - run.sh exited with 143 (TERM), 130 (INT) or 129 (HUP),
#   - the mock server, the `nsh test` process, the watchdog and every process of the
#     test's process group are gone,
#   - the bystander is still running,
#   - the runner's temporary folder is gone.
# Exit code 0 means all of that held. Any other code means it did not.
# macOS Bash 3.2 is enough. It never uses pkill, killall or a process name.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
signal="${1:-TERM}"
case "$signal" in
  TERM) want=143 ;;
  INT) want=130 ;;
  HUP) want=129 ;;
  *) echo "usage: check-interrupt.sh [TERM|INT|HUP]" >&2; exit 2 ;;
esac

scratch="$(mktemp -d)"
pids="$scratch/pids"
log="$scratch/runner.log"
mkdir "$scratch/tmp"
bystander=""
runner=""
cleanup() {
  [ -z "$bystander" ] || kill "$bystander" 2>/dev/null || true
  # Only if the check itself failed early: stop the runner it started.
  [ -z "$runner" ] || ! kill -0 "$runner" 2>/dev/null || kill -TERM "$runner" 2>/dev/null || true
  rm -rf "$scratch"
}
trap cleanup EXIT

problems=0
check() { # $1 message, rest: a command that must succeed
  local message="$1"; shift
  if "$@"; then echo "ok:   $message"; else echo "FAIL: $message"; problems=$((problems + 1)); fi
}
gone() { ! kill -0 "$1" 2>/dev/null; }
group_gone() { ! ps -A -o pgid= | tr -d ' ' | grep -qx "$1"; }

sleep 600 &
bystander=$!

# Job control: the runner gets its own group, and SIGINT is not ignored for it.
set -m
TMPDIR="$scratch/tmp" E2E_PIDS_FILE="$pids" E2E_TIMEOUT=900 "$here/run.sh" "$here/must-fail/slow" >"$log" 2>&1 &
runner=$!
set +m

# Wait for `nsh test` to start (the first build can take minutes), then a little more.
deadline=$(( $(date +%s) + 1500 ))
nsh=""
while [ "$(date +%s)" -lt "$deadline" ]; do
  nsh="$(sed -n 's/^nsh=\([0-9][0-9]*\)$/\1/p' "$pids" 2>/dev/null | head -1)"
  [ -z "$nsh" ] || break
  kill -0 "$runner" 2>/dev/null || break
  sleep 1
done
if [ -z "$nsh" ]; then
  echo "FAIL: the runner never started the test (log below)"; cat "$log"; exit 1
fi
sleep 10
mock="$(sed -n 's/^mock=\([0-9][0-9]*\)$/\1/p' "$pids" | head -1)"
watch="$(sed -n 's/^watch=\([0-9][0-9]*\)$/\1/p' "$pids" | head -1)"
echo "runner=$runner mock=$mock nsh=$nsh watchdog=$watch bystander=$bystander"
check "before the signal, the test is running" kill -0 "$nsh"
check "before the signal, the mock is running" kill -0 "$mock"

kill -"$signal" "$runner"
status=0
wait "$runner" || status=$?
runner=""
check "the runner exited with $want after $signal (got $status)" test "$status" -eq "$want"
sleep 1
check "the mock server is gone" gone "$mock"
check "the nsh test process is gone" gone "$nsh"
check "every process of the test's group is gone" group_gone "$nsh"
check "the watchdog is gone" gone "$watch"
check "the bystander is still running" kill -0 "$bystander"
check "the runner's temporary folder is gone" test -z "$(ls -A "$scratch/tmp")"
[ "$problems" -eq 0 ] && echo "all checks held" || { echo "$problems check(s) failed. Runner log:"; cat "$log"; }
[ "$problems" -eq 0 ]
