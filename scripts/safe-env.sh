#!/usr/bin/env bash
# Runs a command with settings that cannot reach the user's real Jira setup.
#
#   scripts/safe-env.sh COMMAND [ARGS...]   run COMMAND with the safe settings
#   scripts/safe-env.sh --check             exit 0 if this shell already has exactly those settings
#
# The app runs `Setup.check()` when it starts. That can read the real config file, run the user's
# `token_command`, read their credentials.json (the token file) and call the real Jira site. So every command of ours that can run
# app code (the visual check, `nsh run`, `nsh package` and its app, `nsh test`, `cargo test`) goes
# through this script. It:
#   1. removes every exported variable whose name starts with JIRA, ATLASSIAN or PROJI (any case),
#      so no token, site or folder setting is inherited, and stops with exit 97 if one is left;
#   2. makes two new empty temporary folders and sets PROJI_CONFIG_DIR and PROJI_DATA_DIR to them,
#      so the app finds no config file and saves nothing in a real folder;
#   3. sets JIRA_API_BASE to http://127.0.0.1:9, a loopback address with nothing listening, so
#      even a config file could reach nothing: the app then opens no credentials.json and runs no command either.
# It prints no value. It does not use `exec`: it must remove the folders when the command ends. It
# starts COMMAND as a child, keeps its standard input, passes on TERM, INT and HUP to it, waits for it,
# and exits with its exit code (143, 130 or 129 after such a signal). It never uses pkill or a name.
#
# A normal launch of the app by the user (double-click, `open`) does NOT use this script: it uses
# the user's real settings, as it should.
#
# Self-test for the gate: SAFE_ENV_SELFTEST=clear-fails skips step 1, as if removing had failed, so
# that you can see the script refuse to run the command. It only makes the script stricter.
set -u
DEAD_BASE="http://127.0.0.1:9"

# Names of exported variables that could reach real settings, one for each line. Returns 2 if it
# cannot list them: the caller must stop then.
risky_names() {
  local all
  all="$(compgen -e)" || return 2
  local status=0
  printf '%s\n' "$all" | grep -Ei '^(JIRA|ATLASSIAN|PROJI)' || status=$?
  [ "$status" -le 1 ] || return 2
  return 0
}

if [ "${1:-}" = "--check" ]; then
  extra="$(risky_names)" || exit 1
  extra="$(printf '%s\n' "$extra" | grep -Evx 'JIRA_API_BASE|PROJI_CONFIG_DIR|PROJI_DATA_DIR' || true)"
  [ -z "$extra" ] || exit 1
  [ "${JIRA_API_BASE-}" = "$DEAD_BASE" ] || exit 1
  for dir in "${PROJI_CONFIG_DIR-}" "${PROJI_DATA_DIR-}"; do
    [ -n "$dir" ] && [ -d "$dir" ] && [ -z "$(ls -A "$dir")" ] || exit 1
  done
  exit 0
fi

if [ "$#" -eq 0 ]; then
  echo "usage: scripts/safe-env.sh COMMAND [ARGS...]" >&2
  exit 2
fi

names="$(risky_names)" || { echo "error: could not list the settings to clear, so nothing was run" >&2; exit 97; }
if [ "${SAFE_ENV_SELFTEST:-}" != "clear-fails" ]; then
  while IFS= read -r name; do
    [ -z "$name" ] || unset "$name" || true
  done <<<"$names"
fi
left="$(risky_names)" || { echo "error: could not check the settings, so nothing was run" >&2; exit 97; }
if [ -n "$left" ]; then
  echo "error: could not clear the Jira and proji settings, so nothing was run" >&2
  exit 97
fi

root="$(mktemp -d)" || { echo "error: could not make the temporary folders" >&2; exit 97; }
child=""
cleanup() { rm -rf "$root"; }
trap cleanup EXIT
forward() { [ -z "$child" ] || kill -"$1" "$child" 2>/dev/null || true; }
trap 'forward TERM' TERM
trap 'forward INT' INT
trap 'forward HUP' HUP
mkdir "$root/config" "$root/data" || exit 97
export PROJI_CONFIG_DIR="$root/config" PROJI_DATA_DIR="$root/data" JIRA_API_BASE="$DEAD_BASE"
# Tells verify.sh that it was already started again, so that it does not loop.
export SAFE_ENV_ACTIVE=1

"$@" <&0 &
child=$!
wait "$child"
status=$?
# A signal that this script caught ends `wait` early. Wait for the child itself.
while kill -0 "$child" 2>/dev/null; do
  wait "$child"
  status=$?
done
exit "$status"
