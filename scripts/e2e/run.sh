#!/usr/bin/env bash
# The end-to-end runner. See docs/verification.md. Works with macOS Bash 3.2.
#
#   scripts/e2e/run.sh                run every scenario in scripts/e2e/scenarios
#   scripts/e2e/run.sh DIR...         run only these scenario folders
#   E2E_SCENARIOS=DIR scripts/e2e/run.sh   look for scenarios in DIR instead
#   E2E_PIDS_FILE=FILE ...            also write the IDs of the processes that it starts
#
# A scenario folder holds:
#   scenario.conf   fixture=<file in scripts/e2e/fixtures>, token=fake|none, and either
#                   test=<file in tests/e2e> (runs `nsh test`, the real Rust core) or
#                   client=<file in the scenario folder> (a Python script that sends
#                   requests to the mock, for requests the app cannot send);
#                   rules=<file in the scenario folder, optional>
#   config.toml     the settings file for the run
#   <rules file>    the mock server's rules (optional)
#
# Each scenario gets its own temporary config and data folders, mock server, port and
# logs. It fails if:
#   - the test or client fails,
#   - the mock server logged an unknown request,
#   - the fake token is in any log or in the data folder or config folder, in any form
#     (plain, percent-encoded, Base64 of email:token, standard and URL-safe, with and
#     without padding: see leaks.py),
#   - config.toml in the config folder differs from the scenario's input,
#   - a credentials.json is in the scenario's input, or appears in the config folder during
#     the run. (A run that sets JIRA_API_BASE never reads that file. A file there is a
#     mistake, and it would hold a token. The leak scan covers it too.)
# The runner fails if it finds no scenario.
#
# Processes. The mock server, the test and the watchdog each start in their own process
# group (job control), so that the whole group can be stopped by its ID without stopping
# the runner. On EXIT, INT, TERM and HUP the runner stops only these groups, and removes
# its temporary folder. The exit code after a signal is 128 plus the signal number (130
# INT, 143 TERM, 129 HUP). It never signals a group that is not its own child's, never the
# runner's own group, and never uses pkill, killall or a name. It never uses the real
# settings, the real credentials.json or a real Jira site.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
cd "$repo" || exit 1
E2E_TIMEOUT="${E2E_TIMEOUT:-300}"
own_pgid="$(ps -o pgid= -p $$ | tr -d ' ')"

mock_pid=""
watch_pid=""
nsh_pid=""
work=""

# Stops the group that the child with this process ID leads, and waits for the child.
# Safe: it signals only if some process has this group ID, and never the runner's own.
stop_group() {
  local pid="$1" i
  [ -n "$pid" ] || return 0
  case "$pid" in *[!0-9]*) return 0 ;; esac
  [ "$pid" != "$own_pgid" ] || return 0
  [ "$pid" != "$$" ] || return 0
  if ps -A -o pgid= | tr -d ' ' | grep -qx "$pid"; then
    kill -TERM -- "-$pid" 2>/dev/null
    i=0
    while [ "$i" -lt 30 ] && ps -A -o pgid= | tr -d ' ' | grep -qx "$pid"; do
      sleep 0.1
      i=$((i + 1))
    done
    kill -KILL -- "-$pid" 2>/dev/null || true
  fi
  wait "$pid" 2>/dev/null || true
}

stop_all() {
  stop_group "$watch_pid"
  stop_group "$nsh_pid"
  stop_group "$mock_pid"
  watch_pid=""
  nsh_pid=""
  mock_pid=""
}

cleanup() {
  stop_all
  [ -z "$work" ] || rm -rf "$work"
  work=""
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

note_pids() {
  [ -z "${E2E_PIDS_FILE:-}" ] || printf 'mock=%s\nnsh=%s\nwatch=%s\n' "$mock_pid" "$nsh_pid" "$watch_pid" > "$E2E_PIDS_FILE"
}

conf() { # $1 file, $2 key
  sed -n "s/^$2=//p" "$1" | head -1
}

# Scenario folders: the arguments, or every folder in the scenarios folder.
dirs=()
if [ "$#" -gt 0 ]; then
  for arg in "$@"; do dirs+=("$arg"); done
else
  root="${E2E_SCENARIOS:-$here/scenarios}"
  if [ ! -d "$root" ]; then
    echo "error: scenarios folder not found: $root" >&2
    exit 1
  fi
  for d in "$root"/*/; do
    [ -f "${d}scenario.conf" ] && dirs+=("${d%/}")
  done
fi
if [ "${#dirs[@]}" -eq 0 ]; then
  echo "error: found no end-to-end scenarios" >&2
  exit 1
fi

pass=0
failed=0
failed_names=""
for dir in "${dirs[@]}"; do
  name="$(basename "$dir")"
  conf_file="$dir/scenario.conf"
  fail() {
    echo "--- FAIL $name: $1"
    failed=$((failed + 1))
    failed_names="$failed_names $name"
  }
  config_mode=""
  [ ! -f "$conf_file" ] || config_mode="$(conf "$conf_file" config)"
  if [ ! -f "$conf_file" ] || { [ "$config_mode" != none ] && [ ! -f "$dir/config.toml" ]; }; then
    fail "the folder has no scenario.conf or config.toml"
    continue
  fi
  test_file="$(conf "$conf_file" test)"
  client="$(conf "$conf_file" client)"
  fixture="$(conf "$conf_file" fixture)"
  rules="$(conf "$conf_file" rules)"
  token_mode="$(conf "$conf_file" token)"
  if [ -e "$dir/credentials.json" ] || [ -L "$dir/credentials.json" ]; then
    fail "the scenario input must not hold credentials.json (it would hold a token)"
    continue
  fi
  if [ -n "$client" ]; then
    if [ ! -f "$dir/$client" ]; then
      fail "client '$client' not found in the scenario folder"
      continue
    fi
  elif [ -z "$test_file" ] || [ ! -f "$repo/tests/e2e/$test_file" ]; then
    fail "test file '$test_file' not found in tests/e2e"
    continue
  fi
  if [ -z "$fixture" ] || [ ! -f "$here/fixtures/$fixture" ]; then
    fail "fixture '$fixture' not found"
    continue
  fi
  if [ -n "$rules" ] && [ ! -f "$dir/$rules" ]; then
    fail "rules file '$rules' not found"
    continue
  fi
  echo "=== $name"
  work="$(mktemp -d)"
  mkdir -p "$work/config" "$work/data"
  [ "$config_mode" = none ] || cp "$dir/config.toml" "$work/config/config.toml"
  fixture_path="$here/fixtures/$fixture"

  # Job control gives each background job its own process group.
  mock_args=(--port-file "$work/port" --fixture "$fixture_path")
  [ -z "$rules" ] || mock_args+=(--scenario "$dir/$rules")
  set -m
  python3 -I "$here/mock_jira.py" "${mock_args[@]}" >"$work/mock.log" 2>&1 &
  mock_pid=$!
  set +m
  note_pids
  deadline=$(( $(date +%s) + 10 ))
  while [ ! -s "$work/port" ]; do
    if ! kill -0 "$mock_pid" 2>/dev/null || [ "$(date +%s)" -ge "$deadline" ]; then
      break
    fi
    sleep 0.1
  done
  if [ ! -s "$work/port" ]; then
    fail "the mock server did not start (see its log below)"
    python3 -I "$here/leaks.py" redact "$fixture_path" "$dir/config.toml" < "$work/mock.log"
    stop_all
    rm -rf "$work"; work=""
    continue
  fi
  port="$(cat "$work/port")"
  token="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["auth"]["token"])' "$fixture_path")"
  if [ -z "$token" ]; then
    fail "the fixture has no fake token"
    stop_all
    rm -rf "$work"; work=""
    continue
  fi

  # Remove everything that could reach real settings, then set our own. Use `-E`: the sed
  # on macOS does not support `\|`, so a basic pattern would match nothing.
  unset_names="$(env | sed -nE 's/^((JIRA|ATLASSIAN|PROJI)[A-Za-z0-9_]*)=.*/\1/p')"
  status=0
  set -m
  (
    for var in $unset_names; do unset "$var"; done
    # Never start a test with a real setting. This prints no names or values.
    if env | grep -qE '^(JIRA|ATLASSIAN|PROJI)[A-Za-z0-9_]*='; then
      echo "error: could not clear the Jira and proji settings, so the test did not start"
      exit 97
    fi
    export PROJI_CONFIG_DIR="$work/config" PROJI_DATA_DIR="$work/data"
    # The tests that open the real App.tsx refuse to start without this: they must run only here.
    export PROJI_E2E=1
    export JIRA_API_BASE="http://127.0.0.1:$port"
    if [ "$token_mode" = "none" ]; then :; else export JIRA_API_TOKEN="$token"; fi
    # Shorter than the default 30 seconds, so a timeout scenario is quick.
    export PROJI_HTTP_TIMEOUT_MS=2000
    if [ -n "$client" ]; then
      exec python3 -I "$dir/$client" "http://127.0.0.1:$port"
    fi
    cd "$repo/tests/e2e" && exec nsh test "$test_file"
  ) >"$work/nsh.log" 2>&1 &
  nsh_pid=$!
  # The watchdog stops only this scenario's group, by its ID. A TERM from the runner
  # ends the watchdog and its `sleep` (they are one group).
  (
    sleeper=""
    trap '[ -z "$sleeper" ] || kill "$sleeper" 2>/dev/null; exit 0' TERM
    sleep "$E2E_TIMEOUT" &
    sleeper=$!
    wait "$sleeper" 2>/dev/null
    kill -TERM -- "-$nsh_pid" 2>/dev/null
  ) &
  watch_pid=$!
  set +m
  note_pids
  wait "$nsh_pid" || status=$?
  # The test ended. Stop anything of its group that is left, and the watchdog.
  stop_group "$watch_pid"; watch_pid=""
  stop_group "$nsh_pid"; nsh_pid=""

  problem=""
  [ "$status" -eq 0 ] || problem="the test or client failed with exit code $status"
  if grep -q "unknown mock request:" "$work/mock.log"; then
    problem="${problem:+$problem; }the mock server got an unknown request"
  fi
  # The token must not be in any output or saved file, in any form. leaks.py prints
  # the name of the form and the file, never a value.
  leaks="$(python3 -I "$here/leaks.py" scan "$fixture_path" "$dir/config.toml" \
    --skip "$work/config/config.toml" "$work/nsh.log" "$work/mock.log" "$work/data" "$work/config" 2>&1)" \
    || problem="${problem:+$problem; }the fake token leaked:"$'\n'"$leaks"
  # No credentials.json may appear during a run, whatever is in it.
  if [ -e "$work/config/credentials.json" ] || [ -L "$work/config/credentials.json" ]; then
    problem="${problem:+$problem; }a credentials.json appeared in the config folder during the run"
  fi
  # config.toml is the input. It must not have changed.
  if [ "$config_mode" = none ]; then
    [ ! -e "$work/config/config.toml" ] \
      || problem="${problem:+$problem; }a config.toml appeared in a run that has none"
  else
    cmp -s "$dir/config.toml" "$work/config/config.toml" \
      || problem="${problem:+$problem; }config.toml was changed during the run"
  fi

  if [ -z "$problem" ]; then
    echo "--- PASS $name"
    pass=$((pass + 1))
  else
    fail "$problem"
    echo "--- output (tail, forms of the token hidden):"
    tail -25 "$work/nsh.log" | python3 -I "$here/leaks.py" redact "$fixture_path" "$dir/config.toml"
    echo "--- mock server log (tail, forms of the token hidden):"
    tail -10 "$work/mock.log" | python3 -I "$here/leaks.py" redact "$fixture_path" "$dir/config.toml"
  fi
  stop_all
  rm -rf "$work"
  work=""
done
echo "end-to-end scenarios: $pass passed, $failed failed$failed_names"
[ "$failed" -eq 0 ] && [ "$pass" -gt 0 ]
