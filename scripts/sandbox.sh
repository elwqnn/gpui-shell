#!/usr/bin/env bash
# Run the real shell in a nested Hyprland with its own runtime dir and session
# bus, so nothing reaches the user's session. The window sits on workspace 10.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: scripts/sandbox.sh <command>

  start             Build gpuishell in nix develop, start the nested Hyprland
                    and run the shell in it. GPUISHELL_BIN runs another binary
                    as is, with no build.
  capture <out.png> [seconds]
                    Screenshot the sandbox output with grim after a delay
                    (default 1 s: popups and icons map asynchronously).
  notify <args>     notify-send on the sandbox bus.
  input <text>      gpuishell --input <text> against the sandbox shell.
  run <cmd...>      Run any command inside the sandbox (hyprctl, busctl --user...).
  stop              Kill every sandbox process and remove its files.

$SANDBOX_DIR (default /tmp/gpuishell-sb-$UID) is the sandbox XDG_RUNTIME_DIR and
holds its logs and config copy. Keep it short: Hyprland's socket paths must fit.
EOF
}

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
SELF=$ROOT/scripts/sandbox.sh
DIR=${SANDBOX_DIR:-/tmp/gpuishell-sb-$(id -u)}
BIN=${GPUISHELL_BIN:-$ROOT/target/debug/gpuishell}

die() { echo "sandbox: $*" >&2; exit 1; }

# Every sandbox process carries this, which is how stop finds them all.
sandbox_env() {
  env -u DISPLAY -u HL_EXEC_RULE_TOKEN -u HL_INITIAL_WORKSPACE_TOKEN \
    XDG_RUNTIME_DIR="$DIR" \
    WAYLAND_DISPLAY="$(cat "$DIR/wayland" 2>/dev/null)" \
    HYPRLAND_INSTANCE_SIGNATURE="$(cat "$DIR/signature" 2>/dev/null)" \
    DBUS_SESSION_BUS_ADDRESS="unix:path=$DIR/bus" \
    XDG_CONFIG_HOME="$DIR/config" XDG_CACHE_HOME="$DIR/cache" \
    XDG_CURRENT_DESKTOP=Hyprland "$@"
}

# sandbox_env plus the nix runtime env that start saved for its own build.
shell_env() {
  local envs
  mapfile -t envs <"$DIR/shell.env"
  sandbox_env "${envs[@]}" "$@"
}

# wait_for <tenths> <command...>
wait_for() {
  local n=$1; shift
  until "$@"; do
    ((n-- > 0)) || return 1
    sleep 0.1
  done
}

# A crashed shell leaves its socket file behind: require a listener on it.
running() {
  [[ -n $(ss -Hxl src "$DIR/gpuishell.sock" 2>/dev/null) ]] ||
    die "shell not running (see $DIR/gpuishell.log, or stop and start)"
}

sandbox_pids() {
  grep -lzxF "XDG_RUNTIME_DIR=$DIR" /proc/[0-9]*/environ 2>/dev/null | cut -d/ -f3 || true
}

has_sockets() {
  local s
  for s in "$DIR"/hypr/*/.socket.sock; do [[ -S $s ]] && basename "$(dirname "$s")" >"$DIR/signature"; done
  for s in "$DIR"/wayland-*; do [[ -S $s ]] && basename "$s" >"$DIR/wayland"; done
  [[ -s $DIR/signature && -s $DIR/wayland ]]
}

has_monitor() { sandbox_env hyprctl monitors 2>/dev/null | grep -q '^Monitor'; }

fail() {
  echo "sandbox: $*" >&2
  tail -n 20 "$DIR"/*.log >&2 2>/dev/null || true
  stop
  exit 1
}

start() {
  [[ -e $DIR ]] && die "$DIR exists: already running? run stop first"
  # $DIR/hypr/<61-char signature>/.socket2.sock must fit in 108 bytes.
  ((${#DIR} <= 26)) || die "SANDBOX_DIR is longer than 26 characters"
  [[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} ]] || die "needs a host Hyprland session"
  local envs=() ld mesa icd e
  if [[ -z ${GPUISHELL_BIN:-} ]]; then
    # Same build as `cargo run` in the dev shell. It links the nix glibc, and the
    # host's Vulkan drivers need a newer one ("Failed to create surface"): run it
    # with the dev shell's libraries and the flake's mesa.
    ld=$(cd "$ROOT" && nix develop --command sh -c 'cargo build -p gpuishell >&2 && echo "$LD_LIBRARY_PATH"')
    mesa=$(nix build --no-link --print-out-paths --inputs-from "$ROOT" nixpkgs#mesa)
    icd=$(printf '%s:' "$mesa"/share/vulkan/icd.d/*.json)
    envs=("LD_LIBRARY_PATH=$ld" "VK_ICD_FILENAMES=${icd%:}" "VK_LOADER_LAYERS_DISABLE=~all~")
  fi
  [[ -x $BIN ]] || die "no binary at $BIN"

  mkdir -m 700 "$DIR" "$DIR/cache" "$DIR/config"
  touch "$DIR/.sandbox"
  for e in "${envs[@]}"; do echo "$e"; done >"$DIR/shell.env"
  # The shell writes state.toml and the ;cfg editor writes config.toml: give it a copy.
  local conf=${XDG_CONFIG_HOME:-$HOME/.config} f
  for f in "$conf"/*; do [[ ${f##*/} == gpuishell ]] || ln -s "$f" "$DIR/config/"; done
  [[ -d $conf/gpuishell ]] && cp -rL "$conf/gpuishell" "$DIR/config/"

  # No servicedir: the sandbox bus never activates the host's D-Bus services.
  cat >"$DIR/bus.conf" <<EOF
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:path=$DIR/bus</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
EOF
  sandbox_env dbus-daemon --config-file="$DIR/bus.conf" --fork --nopidfile >/dev/null || fail "dbus-daemon did not start"

  # Auto scale picks 2 on a HiDPI host, which leaves no room for the launcher.
  cat >"$DIR/hyprland.lua" <<'EOF'
hl.monitor({ output = "", mode = "preferred", position = "auto", scale = 1 })
hl.config({
    misc = { disable_hyprland_logo = true, disable_splash_rendering = true },
    xwayland = { enabled = false },
    ecosystem = { no_update_news = true, no_donation_nag = true },
})
EOF
  # The host spawns it so the window lands on workspace 10 and keeps rendering there.
  hyprctl dispatch "hl.dsp.exec_cmd('\"$SELF\" _compositor \"$DIR\"', {workspace = '10 silent', render_unfocused = true})" >/dev/null ||
    fail "host hyprctl dispatch failed"
  wait_for 100 has_sockets || fail "nested Hyprland did not start"
  wait_for 100 has_monitor || fail "nested Hyprland has no output"
  sandbox_env hyprctl dismissnotify >/dev/null # the "started without start-hyprland" banner

  shell_env setsid "$BIN" >"$DIR/gpuishell.log" 2>&1 </dev/null &
  wait_for 300 test -S "$DIR/gpuishell.sock" || fail "gpuishell did not start"
  echo "sandbox up: $DIR (logs: $DIR/*.log)"
}

# Runs from the host Hyprland: keep the host socket reachable, swap everything else.
_compositor() {
  DIR=$1
  [[ $WAYLAND_DISPLAY == /* ]] || WAYLAND_DISPLAY=$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY
  exec env -u DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE \
    XDG_RUNTIME_DIR="$DIR" WAYLAND_DISPLAY="$WAYLAND_DISPLAY" \
    DBUS_SESSION_BUS_ADDRESS="unix:path=$DIR/bus" \
    HYPRLAND_NO_SD_VARS=1 HYPRLAND_NO_SD_NOTIFY=1 \
    Hyprland -c "$DIR/hyprland.lua" >"$DIR/hyprland.log" 2>&1
}

stop() {
  local pids n sig
  # Only a dir that start made: a wrong SANDBOX_DIR must not kill or delete anything.
  if [[ ! -e $DIR/.sandbox ]]; then
    [[ -e $DIR ]] && die "$DIR is not a sandbox, leaving it"
    return 0
  fi
  for n in {1..50}; do
    pids=$(sandbox_pids)
    [[ -n $pids ]] || break
    sig=TERM; ((n < 50)) || sig=KILL
    # shellcheck disable=SC2086
    kill -s $sig $pids 2>/dev/null || true
    sleep 0.1
  done
  rm -rf "$DIR"
}

cmd=${1:-}
shift || true
case $cmd in
  start) start ;;
  stop) stop ;;
  capture) [[ $# -ge 1 ]] || die "usage: capture <out.png> [seconds]"; running; sleep "${2:-1}"; sandbox_env grim "$1" ;;
  notify) running; sandbox_env notify-send "$@" ;;
  input) running; shell_env "$BIN" --input "$*" ;;
  run) [[ -e $DIR ]] || die "not running"; sandbox_env "$@" ;;
  _compositor) _compositor "$@" ;;
  *) usage; [[ $cmd == -h || $cmd == --help ]] ;;
esac
