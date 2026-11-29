#!/usr/bin/env bash
# A local Jira for proji: the mock server with a full fixture, and the real app wired to it.
# Works with macOS Bash 3.2. See docs/verification.md ("Local Jira").
#
#   scripts/local-jira.sh                       start the mock with jira-full.json and open the app
#   scripts/local-jira.sh --fixture NAME        use scripts/e2e/fixtures/NAME(.json) instead
#   scripts/local-jira.sh --server-only         start only the mock; print its address and log; wait
#   scripts/local-jira.sh --keep-data DIR       keep the app's data folder in DIR (to test restarts)
#   scripts/local-jira.sh --port N              listen on this port (needed with --keep-data)
#   scripts/local-jira.sh --fixed-dates         do not move the fixture's calendar days to today
#
# It never uses the real settings, the real credentials.json, the keychain or a real Jira site, and it
# never runs `nsh run`, `open` or Launch Services:
#   1. It starts again under scripts/safe-env.sh. That script removes every JIRA*, ATLASSIAN* and
#      PROJI* variable (exit 97, so nothing starts, if it cannot) and makes two new empty folders. This
#      script then refuses to go on unless `safe-env.sh --check` holds.
#   2. It packages the repository's own app (`nsh package --target macos`) with the bundle ID
#      com.boluatx.proji.local and the name "proji local". NSH keeps its Storage, logs and saved state by
#      bundle ID, so a run is separate from the real app (com.boluatx.proji). Before anything starts it
#      checks that bundle: the ID in Info.plist and in app.json must be exactly that ID, app.json must have no
#      dataDir or logDir, there must be no update source, and the program must be inside our output folder.
#   3. It starts the program INSIDE the bundle directly, with `env -i` and only the variables listed below,
#      so the program has exactly that environment. Nothing in between can change it.
#   4. On exit, TERM, HUP or Ctrl+C (the outer part turns INT into TERM), or when the app closes, it stops
#      the app, the mock and a running package step, by process group ID as scripts/e2e/run.sh does (never
#      pkill, killall or a name), and removes only its own temporary folder. safe-env.sh removes its two
#      folders. A --keep-data folder, and the Storage of com.boluatx.proji.local, are never removed.
#   5. It prints where the mock's log is, and at the end every "unknown mock request:" line.
#
# --keep-data DIR: DIR must be empty or hold the marker file that this script wrote. It can never be in
# ~/Library, in the repository, or be your home folder or / (symbolic links are resolved first). The app
# names its database file after the mock's address, port included, so a restart finds its data only if the
# port is the same: give --port too. A port that is in use is an error.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/.." && pwd)"
self="$here/local-jira.sh"
MARKER="proji local-jira data folder"
MARKER_FILE=".local-jira-keep"
APP_ID="com.boluatx.proji.local"
APP_NAME="proji local"

usage() {
  sed -n '2,10p' "$self" | sed 's/^# \{0,1\}//'
}

die() {
  echo "error: $1" >&2
  exit "${2:-2}"
}

# ---------------------------------------------------------------------------------------------
# Outer part: run the real work under safe-env.sh. A non-interactive shell starts a command with `&`
# with SIGINT ignored, and a shell cannot trap a signal that was ignored when it started. So the inner
# script (started by safe-env.sh with `&`) can never trap INT. This part is a normal foreground
# script: it gets Ctrl+C, and passes it on as TERM, which the inner script does trap. It waits until
# everything has ended, and exits with 130, 143 or 129 after such a signal.
# ---------------------------------------------------------------------------------------------
if [ "${1:-}" != "--inner" ]; then
  case "${1:-}" in -h | --help) usage; exit 0 ;; esac
  child=""
  got=""
  forward() { [ -z "$child" ] || kill -"$1" "$child" 2>/dev/null || true; }
  trap 'got=130; forward TERM' INT
  trap 'got=143; forward TERM' TERM
  trap 'got=129; forward HUP' HUP
  bash "$here/safe-env.sh" bash "$self" --inner "$@" <&0 &
  child=$!
  # A signal that came before $child was saved.
  [ -z "$got" ] || forward TERM
  wait "$child"
  status=$?
  while kill -0 "$child" 2>/dev/null; do
    wait "$child"
    status=$?
  done
  [ -z "$got" ] || exit "$got"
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
pkg_pid=""
mock_pid=""
app_pid=""
work=""
done_cleanup=0

# Stops the process group that the child with this ID leads. It signals only if some process has this
# group ID, and never this script's own group.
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

# Runs on every way out. Signals are ignored while it runs, so a second one cannot cut it short. It stops
# the app first, then the package step, then the mock; and then every other job of this shell, so that
# a child that was started a moment before its ID was saved is stopped too.
cleanup() {
  [ "$done_cleanup" -eq 0 ] || return 0
  done_cleanup=1
  trap '' INT TERM HUP
  stop_group "$app_pid"
  stop_group "$pkg_pid"
  stop_group "$mock_pid"
  local job
  for job in $(jobs -p); do stop_group "$job"; done
  report_unknown
  if [ -n "$work" ]; then
    rm -rf "$work"
    work=""
  fi
}
trap cleanup EXIT
trap 'exit 130' INT # never runs when INT was ignored at start: the outer part sends TERM instead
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

# ---- Package the app and check the bundle, before any server or app starts. ----
program=""
if [ "$server_only" -eq 0 ]; then
  out="$repo/.nsh/local-out"
  # Our own output folder (git-ignored): an old bundle must never be started by mistake.
  case "$out" in "$repo"/.nsh/local-out) rm -rf "$out" ;; *) die "unexpected output folder" 97 ;; esac
  echo "Packaging $APP_NAME ($APP_ID). The first time takes a minute or two (log: $work/package.log)."
  set -m
  (cd "$repo" && nsh package --target macos --id "$APP_ID" --name "$APP_NAME" -o "$out") </dev/null >"$work/package.log" 2>&1 &
  pkg_pid=$!
  set +m
  status=0
  wait "$pkg_pid" || status=$?
  pkg_pid=""
  if [ "$status" -ne 0 ]; then
    echo "error: packaging failed (exit $status). The end of its log:" >&2
    tail -20 "$work/package.log" >&2
    exit 1
  fi
  app=""
  count=0
  for found in "$out"/*.app; do
    [ -d "$found" ] || continue
    app="$found"
    count=$((count + 1))
  done
  [ "$count" -eq 1 ] || die "expected exactly one .app in $out, found $count" 97
  checked="$(python3 -I "$here/local-jira-prep.py" bundle "$app" "$out")" || die "the packaged app is not the one that may be started, so nothing was started" 97
  case "$checked" in program=/*) program="${checked#program=}" ;; *) die "the bundle check gave no program" 97 ;; esac
  [ -x "$program" ] || die "the program of the bundle is not executable" 97
fi

# ---- The mock, in its own process group. ----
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
api_base="http://127.0.0.1:$mock_port"

# ---- Made-up settings for the app. The config folder is the empty one that safe-env.sh made. ----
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

echo "=== local Jira: fixture $fixture_name on $api_base"
echo "mock log:    $work/mock.log"
[ "${shifted:-0}" = "0" ] || echo "dates:       the fixture's calendar days moved by $shifted days, to today"
[ -z "$keep_real" ] || [ -n "$port" ] || echo "note:        --keep-data without --port: the app names its database after the port, so a restart will not find this data"

if [ "$server_only" -eq 1 ]; then
  echo "Only the mock is running at $api_base. The app is not started. To open the app on this data, stop this"
  echo "and run scripts/local-jira.sh (it starts its own mock and the checked app). Press Ctrl+C to stop."
  while kill -0 "$mock_pid" 2>/dev/null; do sleep 0.5; done
  echo "error: the mock server stopped. Its error output:" >&2
  tail -20 "$work/mock.err" >&2
  exit 1
fi

# ---- The environment of the app: exactly these variables, and nothing else. ----
# HOME: NSH keeps Storage, logs and saved window state under it, by bundle ID (so under
#   ~/Library/Application Support/com.boluatx.proji.local, not the real app's folder), and macOS needs it.
# PATH: a fixed system path. The app starts no helper that needs the user's own tools.
# TMPDIR: the system's temporary folder (the one safe-env.sh left), for scratch files.
# USER and LANG: the name of the person and the locale, for system calls and text formats.
# PROJI_CONFIG_DIR, PROJI_DATA_DIR, JIRA_API_BASE, JIRA_API_TOKEN: the four made-up settings.
user="${USER:-$(id -un)}"
lang="${LANG:-en_US.UTF-8}"
tmp="${TMPDIR:-/tmp}"

# The last check before anything can run app code. It reads the values that will be passed on.
check_settings() {
  case "$HOME" in /*) [ -d "$HOME" ] || return 1 ;; *) return 1 ;; esac
  case "$api_base" in "http://127.0.0.1:$mock_port") ;; *) return 1 ;; esac
  case "$token" in FAKE*) ;; *) return 1 ;; esac
  [ -d "$config_dir" ] && [ -d "$data_dir" ] && [ -f "$config_dir/config.toml" ] || return 1
  case "$config_dir" in /*) ;; *) return 1 ;; esac
  case "$data_dir" in /*) ;; *) return 1 ;; esac
  case "$(lower "$config_dir")$(lower "$data_dir")" in
    *"/library/application support/"*) return 1 ;;
  esac
  [ -n "$program" ] && [ -x "$program" ] || return 1
  case "$program" in "$repo"/.nsh/local-out/*) ;; *) return 1 ;; esac
  return 0
}
check_settings || die "the settings are not the safe ones, so the app was not started" 97
# The bundle again, just before the start: it must still be the one that was checked after packaging.
again="$(python3 -I "$here/local-jira-prep.py" bundle "$app" "$out")" || die "the packaged app changed, so it was not started" 97
[ "$again" = "program=$program" ] || die "the packaged app changed, so it was not started" 97

echo "Opening $APP_NAME. Close its window, or press Ctrl+C here, to stop everything."
started=$SECONDS
set -m
/usr/bin/env -i \
  HOME="$HOME" PATH="/usr/bin:/bin:/usr/sbin:/sbin" TMPDIR="$tmp" USER="$user" LANG="$lang" \
  PROJI_CONFIG_DIR="$config_dir" PROJI_DATA_DIR="$data_dir" JIRA_API_BASE="$api_base" JIRA_API_TOKEN="$token" \
  "$program" </dev/null &
app_pid=$!
set +m

# Wait for the app, and stop if the mock dies. Polling keeps a signal's latency under half a second.
status=0
while kill -0 "$app_pid" 2>/dev/null; do
  if ! kill -0 "$mock_pid" 2>/dev/null; then
    echo "error: the mock server stopped, so the app is stopped. Its error output:" >&2
    tail -20 "$work/mock.err" >&2
    status=1
    break
  fi
  sleep 0.5
done
if [ "$status" -eq 0 ]; then
  wait "$app_pid" || status=$?
  [ $((SECONDS - started)) -ge 3 ] || echo "note: the app ended after less than 3 seconds (exit $status). See its output above." >&2
fi
exit "$status"
