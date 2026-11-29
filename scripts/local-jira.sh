#!/usr/bin/env bash
# A local Jira for proji: the mock server with a full fixture, and the dev app wired to it.
# Works with macOS Bash 3.2. See docs/verification.md ("Local Jira").
#
#   scripts/local-jira.sh                       start the mock with jira-full.json and open the dev app
#   scripts/local-jira.sh --fixture NAME        use scripts/e2e/fixtures/NAME(.json) instead
#   scripts/local-jira.sh --server-only         start only the mock, print the safe settings, wait
#   scripts/local-jira.sh --keep-data DIR       keep the app's data folder in DIR (to test restarts)
#   scripts/local-jira.sh --port N              listen on this port (needed with --keep-data: see below)
#   scripts/local-jira.sh --fixed-dates         do not move the fixture's calendar days to today
#
# It never uses the real settings, the real credentials.json, the keychain or a real Jira site:
#   1. It starts again under scripts/safe-env.sh. That script removes every JIRA*, ATLASSIAN* and
#      PROJI* variable (and stops with exit 97, so nothing starts, if it cannot), and makes two new
#      empty temporary folders. This script then refuses to go on unless `safe-env.sh --check` holds.
#   2. It writes a made-up config.toml into the new config folder and sets exactly four variables:
#      PROJI_CONFIG_DIR, PROJI_DATA_DIR, JIRA_API_BASE (the mock on 127.0.0.1) and JIRA_API_TOKEN
#      (the fixture's fake token, which must start with FAKE). It checks this again just before the
#      app starts. The app accepts a JIRA_API_BASE only if it is a loopback address, and then reads
#      the token only from JIRA_API_TOKEN (never credentials.json): see ext/jira/src/endpoint.rs and
#      token.rs.
#   3. On exit, Ctrl+C, TERM or HUP it stops only the process groups that it started (by their IDs,
#      as scripts/e2e/run.sh does: never pkill, killall or a name) and removes only its own
#      temporary folder. safe-env.sh removes its two folders. A --keep-data folder is never removed.
#   4. It prints where the mock's log is, and at the end every "unknown mock request:" line: they
#      show what the mock cannot serve yet.
#
# --keep-data DIR: DIR must be empty or hold the marker file that this script wrote. It can never
# be in ~/Library, in the repository, or be your home folder or / (symbolic links are resolved
# first). The app names its database file after the mock's address, port included, so a restart
# finds its data only if the port is the same: give --port too (the mock needs a --port option for
# that: see the report of the change that added this script).
set -u
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/.." && pwd)"
self="$here/local-jira.sh"
MARKER="proji local-jira data folder"
MARKER_FILE=".local-jira-keep"

usage() {
  sed -n '2,10p' "$self" | sed 's/^# \{0,1\}//'
}

die() {
  echo "error: $1" >&2
  exit "${2:-2}"
}

# ---------------------------------------------------------------------------------------------
# Outer part: run the real work under safe-env.sh, and pass signals on to it.
# ---------------------------------------------------------------------------------------------
if [ "${1:-}" != "--inner" ]; then
  case "${1:-}" in -h | --help) usage; exit 0 ;; esac
  child=""
  forward() { [ -z "$child" ] || kill -"$1" "$child" 2>/dev/null || true; }
  trap 'forward TERM' TERM
  trap 'forward INT' INT
  trap 'forward HUP' HUP
  bash "$here/safe-env.sh" bash "$self" --inner "$@" <&0 &
  child=$!
  wait "$child"
  status=$?
  # A signal that this script caught ends `wait` early. Wait for the child itself.
  while kill -0 "$child" 2>/dev/null; do
    wait "$child"
    status=$?
  done
  exit "$status"
fi
shift

# ---------------------------------------------------------------------------------------------
# Inner part: it runs only inside safe-env.sh's settings.
# ---------------------------------------------------------------------------------------------
fixture_name="jira-full.json"
server_only=0
keep=""
port=""
fixed=""
while [ $# -gt 0 ]; do
  case "$1" in
    --fixture)
      [ $# -ge 2 ] || die "--fixture needs a name"
      fixture_name="$2"
      shift 2
      ;;
    --server-only) server_only=1; shift ;;
    --keep-data)
      [ $# -ge 2 ] || die "--keep-data needs a folder"
      keep="$2"
      shift 2
      ;;
    --port)
      [ $# -ge 2 ] || die "--port needs a number"
      port="$2"
      shift 2
      ;;
    --fixed-dates) fixed="--fixed-dates"; shift ;;
    -h | --help) usage; exit 0 ;;
    *) die "unknown option: $1 (try --help)" ;;
  esac
done

# Only the safe settings of safe-env.sh may be in place now.
bash "$here/safe-env.sh" --check || die "the safe settings are not in place, so nothing was started" 97

case "$fixture_name" in
  '' | */* | .*) die "--fixture takes a file name in scripts/e2e/fixtures, with no folder" ;;
  *.json) ;;
  *) fixture_name="$fixture_name.json" ;;
esac
fixture_src="$here/e2e/fixtures/$fixture_name"
[ -f "$fixture_src" ] || die "fixture not found: scripts/e2e/fixtures/$fixture_name"
case "$port" in
  '') ;;
  *[!0-9]*) die "--port needs a number" ;;
  *) [ "$port" -ge 1024 ] && [ "$port" -le 65535 ] || die "--port must be from 1024 to 65535" ;;
esac
mock="$here/e2e/mock_jira.py"
if [ -n "$port" ] && ! grep -q '"--port"' "$mock"; then
  die "scripts/e2e/mock_jira.py has no --port option yet. Change needed: add parser.add_argument(\"--port\", type=int, default=0) and bind ThreadingHTTPServer((\"127.0.0.1\", args.port), Handler)."
fi
command -v python3 >/dev/null 2>&1 || die "python3 not found"
[ "$server_only" -eq 1 ] || command -v nsh >/dev/null 2>&1 || die "nsh not found (use --server-only to start only the mock)"

lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }
physical() { (cd "$1" 2>/dev/null && pwd -P); }

# Checks the --keep-data folder. Sets keep_real (the folder, symbolic links resolved) and
# keep_made (1 if it did not exist). It touches nothing until every check has passed.
check_keep() {
  local raw="$1" parent base real home_phys lib_phys repo_phys root
  case "$raw" in /*) ;; *) raw="$PWD/$raw" ;; esac
  while [ "${raw%/}" != "$raw" ] && [ "$raw" != "/" ]; do raw="${raw%/}"; done
  parent="$(dirname "$raw")"
  base="$(basename "$raw")"
  case "$base" in '' | . | ..) die "--keep-data needs a folder name" ;; esac
  parent="$(physical "$parent")" || die "the folder that should hold $raw does not exist"
  if [ -e "$raw" ] || [ -L "$raw" ]; then
    [ -d "$raw" ] || die "--keep-data: $raw is not a folder"
    real="$(physical "$raw")" || die "--keep-data: cannot open $raw"
    keep_made=0
  else
    real="$parent/$base"
    keep_made=1
  fi
  home_phys="$(physical "$HOME")" || home_phys="$HOME"
  repo_phys="$(physical "$repo")" || repo_phys="$repo"
  lib_phys="$(physical "$HOME/Library")" || lib_phys="$HOME/Library"
  for root in "$HOME/Library" "$home_phys/Library" "$lib_phys" "$repo" "$repo_phys"; do
    root="$(lower "$root")"
    case "$(lower "$real")" in
      "$root" | "$root"/*) die "--keep-data can never be in $root" ;;
    esac
  done
  case "$(lower "$real")" in
    / | "$(lower "$HOME")" | "$(lower "$home_phys")") die "--keep-data can never be / or your home folder" ;;
  esac
  if [ "$keep_made" -eq 0 ]; then
    if [ -n "$(ls -A "$real" 2>/dev/null)" ]; then
      if [ -L "$real/$MARKER_FILE" ] || [ ! -f "$real/$MARKER_FILE" ] || [ "$(head -1 "$real/$MARKER_FILE")" != "$MARKER" ]; then
        die "--keep-data: $real is not empty and has no $MARKER_FILE from this script"
      fi
    fi
  fi
  keep_real="$real"
}

keep_real=""
keep_made=0
[ -z "$keep" ] || check_keep "$keep"

# ---------------------------------------------------------------------------------------------
# Processes and folders. Only ours: each child starts in its own process group (job control).
# ---------------------------------------------------------------------------------------------
own_pgid="$(ps -o pgid= -p $$ | tr -d ' ')"
mock_pid=""
nsh_pid=""
work=""
done_cleanup=0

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

report_unknown() {
  local found
  [ -n "$work" ] && [ -f "$work/mock.log" ] || return 0
  found="$(grep 'unknown mock request:' "$work/mock.log" | sort | uniq -c)"
  if [ -n "$found" ]; then
    echo "--- the mock could not serve these requests (count, line):"
    echo "$found"
  else
    echo "--- the mock served every request that the app sent"
  fi
}

cleanup() {
  [ "$done_cleanup" -eq 0 ] || return 0
  done_cleanup=1
  trap '' INT TERM HUP
  stop_group "$nsh_pid"
  stop_group "$mock_pid"
  report_unknown
  if [ -n "$work" ]; then
    rm -rf "$work"
    work=""
  fi
  # A folder that this script made for --keep-data stays: it holds the marker, not secrets.
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

work="$(mktemp -d)" || die "could not make a temporary folder" 97
case "$work" in /*) ;; *) die "unexpected temporary folder" 97 ;; esac

prepared="$(python3 -I "$here/local-jira-prep.py" "$fixture_src" "$work/fixture.json" $fixed)" || exit 2
email=""
projects=""
start=""
token=""
shifted=""
while IFS= read -r line; do
  case "$line" in
    email=*) email="${line#email=}" ;;
    projects=*) projects="${line#projects=}" ;;
    start=*) start="${line#start=}" ;;
    token=*) token="${line#token=}" ;;
    shifted=*) shifted="${line#shifted=}" ;;
  esac
done <<EOF
$prepared
EOF
[ -n "$email" ] && [ -n "$projects" ] && [ -n "$token" ] || die "the fixture settings could not be read"
case "$token" in FAKE*) ;; *) die "the fixture token is not a fake one" 97 ;; esac

# The mock, in its own process group.
set -- --port-file "$work/port" --fixture "$work/fixture.json"
[ -z "$port" ] || set -- "$@" --port "$port"
set -m
python3 -I "$mock" "$@" >"$work/mock.log" 2>"$work/mock.err" &
mock_pid=$!
set +m
deadline=$(($(date +%s) + 10))
while [ ! -s "$work/port" ]; do
  if ! kill -0 "$mock_pid" 2>/dev/null; then
    echo "error: the mock server stopped before it was ready. Its error output:" >&2
    tail -20 "$work/mock.err" >&2
    exit 1
  fi
  if [ "$(date +%s)" -ge "$deadline" ]; then
    echo "error: the mock server was not ready after 10 seconds (log: $work/mock.log)" >&2
    exit 1
  fi
  sleep 0.1
done
mock_port="$(cat "$work/port")"
case "$mock_port" in '' | *[!0-9]*) die "the mock wrote a bad port" 1 ;; esac

# Made-up settings for the app. The config folder is the empty one that safe-env.sh made.
config_dir="$PROJI_CONFIG_DIR"
if [ -n "$keep_real" ]; then
  data_dir="$keep_real"
  if [ "$keep_made" -eq 1 ]; then mkdir "$data_dir" || die "could not make $data_dir"; fi
  printf '%s\n' "$MARKER" >"$data_dir/$MARKER_FILE"
else
  data_dir="$PROJI_DATA_DIR"
fi
list=""
old_ifs="$IFS"
IFS=,
for name in $projects; do list="${list:+$list, }\"$name\""; done
IFS="$old_ifs"
{
  printf 'site = "https://mock.example.test"\n'
  printf 'email = "%s"\n' "$email"
  printf 'projects = [%s]\n' "$list"
  [ -z "$start" ] || printf 'start_date_field = "%s"\n' "$start"
} >"$config_dir/config.toml"
chmod 600 "$config_dir/config.toml"

api_base="http://127.0.0.1:$mock_port"

# The last check before anything can run app code: only these four settings, nothing real.
check_settings() {
  local names bad
  names="$(compgen -e)" || return 1
  bad="$(printf '%s\n' "$names" | grep -Ei '^(JIRA|ATLASSIAN|PROJI)' | grep -Evx 'JIRA_API_BASE|JIRA_API_TOKEN|PROJI_CONFIG_DIR|PROJI_DATA_DIR')"
  [ -z "$bad" ] || return 1
  case "${JIRA_API_BASE-}" in "http://127.0.0.1:$mock_port") ;; *) return 1 ;; esac
  case "${JIRA_API_TOKEN-}" in FAKE*) ;; *) return 1 ;; esac
  case "${PROJI_CONFIG_DIR-}" in /*) ;; *) return 1 ;; esac
  case "${PROJI_DATA_DIR-}" in /*) ;; *) return 1 ;; esac
  case "$(lower "${PROJI_CONFIG_DIR-}")$(lower "${PROJI_DATA_DIR-}")" in
    *"/library/application support/"*) return 1 ;;
  esac
  return 0
}

echo "=== local Jira: fixture $fixture_name on $api_base"
echo "mock log:    $work/mock.log"
echo "config dir:  $config_dir (a made-up config.toml; no credentials.json)"
echo "data dir:    $data_dir"
[ "${shifted:-0}" = "0" ] || echo "dates:       the fixture's calendar days moved by $shifted days, to today"
[ -z "$keep_real" ] || [ -n "$port" ] || echo "note:        --keep-data without --port: the app names its database after the port, so a restart will not find this data"

if [ "$server_only" -eq 1 ]; then
  echo "Only the mock is running. Start the app with exactly these settings (env -i clears every other one):"
  printf 'env -i HOME=%q PATH=%q PROJI_CONFIG_DIR=%q PROJI_DATA_DIR=%q JIRA_API_BASE=%q JIRA_API_TOKEN=%q nsh run\n' \
    "$HOME" "$PATH" "$config_dir" "$data_dir" "$api_base" "$token"
  echo "Press Ctrl+C to stop the mock. The temporary folders are removed then."
  wait "$mock_pid"
  status=$?
  mock_pid=""
  echo "error: the mock server stopped (exit $status). Its error output:" >&2
  tail -20 "$work/mock.err" >&2
  exit 1
fi

export PROJI_CONFIG_DIR="$config_dir" PROJI_DATA_DIR="$data_dir" JIRA_API_BASE="$api_base" JIRA_API_TOKEN="$token"
check_settings || die "the settings are not the safe ones, so the app was not started" 97

echo "Opening the dev app. Close its window, or press Ctrl+C here, to stop everything."
started=$SECONDS
set -m
(cd "$repo" && nsh run) </dev/null &
nsh_pid=$!
set +m
status=0
wait "$nsh_pid" || status=$?
while kill -0 "$nsh_pid" 2>/dev/null; do
  wait "$nsh_pid" || status=$?
done
nsh_pid=""
if [ "$status" -eq 0 ] && [ $((SECONDS - started)) -lt 5 ]; then
  echo "note: nsh run returned after less than 5 seconds. If the app is still open, it runs on its own now and this script has stopped the mock. Use --server-only and start the app yourself." >&2
fi
exit "$status"
