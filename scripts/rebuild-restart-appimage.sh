#!/usr/bin/env bash
# Rebuild the Linux AppImage with Nexus support and restart a running instance
# from this checkout.
#
# By default the build/restart runs in a detached worker, so the caller returns
# immediately. Use --foreground to wait for it.
#
# The AppImage runtime and the processes running from its /tmp/.mount_S2MM_*
# mount are separate processes. They are stopped before the runtime is stopped,
# otherwise WebKit can crash with SIGBUS when the image is unmounted.
#
# Usage:
#   scripts/rebuild-restart-appimage.sh              # background build + restart
#   scripts/rebuild-restart-appimage.sh --foreground # wait for build + restart
#   scripts/rebuild-restart-appimage.sh --no-build   # restart only
#   scripts/rebuild-restart-appimage.sh --status     # show worker status/log
set -euo pipefail

script_path=$(readlink -f -- "${BASH_SOURCE[0]}")
root=$(cd -- "$(dirname -- "$script_path")/.." && pwd -P)
release_dir="$root/release"
bundle_dir="$root/src-tauri/target/release/bundle/appimage"
log_dir="${XDG_RUNTIME_DIR:-/tmp}"
build_log="$log_dir/s2mm-rebuild.log"
status_file="$log_dir/s2mm-rebuild.status"
pid_file="$log_dir/s2mm-rebuild.pid"
lock_file="$log_dir/s2mm-rebuild.lock"
app_log="$log_dir/s2mm-appimage.log"

usage() {
  cat <<'EOF'
Usage: scripts/rebuild-restart-appimage.sh [options]

  --foreground   Build and restart synchronously (default is background).
  --no-build     Skip the build and only restart a running instance.
  --status       Print the background worker status and recent log lines.
  -h, --help     Show this help.
EOF
}

if [[ "${1:-}" == "--status" ]]; then
  echo "Status: $(cat "$status_file" 2>/dev/null || echo unknown)"
  echo "PID:    $(cat "$pid_file" 2>/dev/null || echo none)"
  echo "Log:    $build_log"
  if [[ -f $build_log ]]; then
    echo
    tail -n 40 "$build_log"
  fi
  exit 0
fi

do_build=1
foreground=0
for arg in "$@"; do
  case "$arg" in
    --foreground) foreground=1 ;;
    --no-build) do_build=0 ;;
    -h|--help) usage; exit 0 ;;
    *)
      echo "Error: unknown argument: $arg" >&2
      usage >&2
      exit 2
      ;;
  esac
done

# --- Detach by default -----------------------------------------------------
if [[ ${S2MM_REBUILD_WORKER:-0} != 1 && $foreground -eq 0 ]]; then
  if [[ -f $pid_file ]]; then
    old_pid=$(cat "$pid_file" 2>/dev/null || true)
    if [[ -n $old_pid ]] && kill -0 "$old_pid" 2>/dev/null; then
      echo "A rebuild is already running (PID $old_pid)."
      echo "Log: $build_log"
      echo "Check with: $script_path --status"
      exit 0
    fi
  fi

  mkdir -p "$log_dir"
  if [[ ! -w $log_dir ]]; then
    echo "Warning: $log_dir is not writable; using /tmp." >&2
    log_dir=/tmp
    build_log="$log_dir/s2mm-rebuild.log"
    status_file="$log_dir/s2mm-rebuild.status"
    pid_file="$log_dir/s2mm-rebuild.pid"
    lock_file="$log_dir/s2mm-rebuild.lock"
    app_log="$log_dir/s2mm-appimage.log"
  fi
  if ! command -v setsid >/dev/null 2>&1; then
    echo "Error: setsid is required for background mode; use --foreground." >&2
    exit 1
  fi

  : > "$build_log"
  S2MM_REBUILD_WORKER=1 setsid -f -- "$script_path" "$@" >>"$build_log" 2>&1 </dev/null
  echo "AppImage rebuild started in the background."
  echo "Log: $build_log"
  echo "Status: $status_file"
  echo "Check with: $script_path --status"
  exit 0
fi

# --- Worker ----------------------------------------------------------------
(
  exec 9>"$lock_file"
  if ! flock -n 9; then
    echo "Another rebuild is already running; exiting."
    exit 0
  fi

  echo "== $(date -Is) rebuild worker $$ =="
  echo running > "$status_file"
  echo $$ > "$pid_file"

  cleanup() {
    local code=$?
    if ((code == 0)); then
      echo done > "$status_file"
    else
      echo failed > "$status_file"
    fi
    rm -f "$pid_file"
  }
  trap cleanup EXIT

  # True when the pid exists and is not a zombie.
  is_running() {
    local pid=$1 state
    [[ -r /proc/$pid/stat ]] || return 1
    state=$(sed -n 's/^.*) \([A-Za-z]\).*$/\1/p' "/proc/$pid/stat" 2>/dev/null || true)
    [[ -n $state && $state != Z ]]
  }

  # Wait up to about 5 seconds for all given pids to exit.
  wait_for_exit() {
    local deadline=$((SECONDS + 5)) pid alive
    while ((SECONDS < deadline)); do
      alive=0
      for pid in "$@"; do
        if is_running "$pid"; then
          alive=1
          break
        fi
      done
      ((alive == 0)) && return 0
      sleep 0.2
    done
    return 1
  }

  stop_pids() {
    local label=$1
    shift
    local pids=("$@")
    ((${#pids[@]} == 0)) && return 0
    echo "Stopping $label (SIGTERM): ${pids[*]}"
    for pid in "${pids[@]}"; do
      kill -TERM "$pid" 2>/dev/null || true
    done
    if ! wait_for_exit "${pids[@]}"; then
      echo "$label did not exit after 5 seconds; sending SIGKILL." >&2
      for pid in "${pids[@]}"; do
        if is_running "$pid"; then
          echo "  SIGKILL $label pid $pid" >&2
          kill -KILL "$pid" 2>/dev/null || true
        fi
      done
      wait_for_exit "${pids[@]}" || true
    fi
  }

  # --- Detect the running instance before building -------------------------
  runtime_pids=()   # AppImage runtime processes (exe is the .AppImage file)
  mount_pids=()     # stalker2mm + WebKit processes from /tmp/.mount_S2MM_*
  running_appimage=""

  for proc in /proc/[0-9]*; do
    pid=${proc#/proc/}
    [[ -e $proc/exe ]] || continue
    target=$(readlink -f -- "$proc/exe" 2>/dev/null) || continue
    # readlink -f appends " (deleted)" when the image was replaced on disk.
    target=${target% (deleted)}
    [[ -n $target ]] || continue

    # AppImage runtime: the image file itself is the executable of this process.
    case "$target" in
      "$release_dir"/*.AppImage|"$bundle_dir"/*.AppImage)
        runtime_pids+=("$pid")
        if [[ -z $running_appimage ]]; then
          running_appimage=$target
        fi
        continue
        ;;
    esac

    # App and WebKit processes running from the AppImage mount. All of them
    # must be gone before the runtime unmounts the image.
    if [[ $target == /tmp/.mount_S2MM_* ]]; then
      mount_pids+=("$pid")
    fi
  done

  instance_running=0
  if ((${#runtime_pids[@]} > 0 || ${#mount_pids[@]} > 0)); then
    instance_running=1
  fi

  if ((instance_running == 1)); then
    echo "Running instance detected."
    [[ -n $running_appimage ]] && echo "  AppImage: $running_appimage"
    ((${#mount_pids[@]} > 0)) && echo "  mount pids: ${mount_pids[*]}"
    ((${#runtime_pids[@]} > 0)) && echo "  runtime pids: ${runtime_pids[*]}"
  else
    echo "No AppImage from this checkout is running."
  fi

  # --- Build ---------------------------------------------------------------
  if ((do_build == 1)); then
    echo "Building AppImage with --features nexus..."
    if ! (cd "$root" && npx tauri build --features nexus --bundles appimage); then
      echo "Error: AppImage build failed; the running instance was left untouched." >&2
      exit 1
    fi
  fi

  newest_built=""
  if [[ -d $bundle_dir ]]; then
    newest_built=$(
      find "$bundle_dir" -maxdepth 1 -type f -name 'S2MM_*_amd64.AppImage' \
        -printf '%T@ %p\n' 2>/dev/null |
        sort -nr |
        head -n 1 |
        cut -d' ' -f2- || true
    )
  fi

  if ((do_build == 1)) && [[ -z $newest_built ]]; then
    echo "Error: build finished but no S2MM_*_amd64.AppImage was found in $bundle_dir" >&2
    exit 1
  fi

  if ((instance_running == 0)); then
    if ((do_build == 1)); then
      echo "Build finished: $newest_built"
    else
      echo "Nothing to restart."
    fi
    exit 0
  fi

  # --- Stop the old instance ----------------------------------------------
  # Stop app/WebKit first, then the runtime that owns the mount. This avoids
  # WebKit SIGBUS when its libraries disappear with the unmounted image.
  stop_pids "mount process" ${mount_pids[@]+"${mount_pids[@]}"}
  stop_pids "AppImage runtime" ${runtime_pids[@]+"${runtime_pids[@]}"}

  # --- Refresh the release copy if that is the remembered path -------------
  if [[ -n $running_appimage && $running_appimage == "$release_dir"/*.AppImage &&
        -n $newest_built && -f $newest_built ]]; then
    echo "Updating $running_appimage from the fresh build..."
    tmp_path="$running_appimage.s2mm-new.$$"
    if cp -f -- "$newest_built" "$tmp_path" &&
       chmod +x -- "$tmp_path" &&
       mv -f -- "$tmp_path" "$running_appimage"; then
      echo "Updated $running_appimage"
    else
      rm -f -- "$tmp_path"
      echo "Warning: could not update $running_appimage; relaunching the fresh bundle instead." >&2
      running_appimage=""
    fi
  fi

  # --- Relaunch ------------------------------------------------------------
  launch_path=""
  if [[ -n $running_appimage && -f $running_appimage && -x $running_appimage ]]; then
    launch_path=$running_appimage
  elif [[ -n $newest_built && -f $newest_built && -x $newest_built ]]; then
    launch_path=$newest_built
  fi

  if [[ -z $launch_path ]]; then
    echo "Error: restart requested but no executable AppImage was found." >&2
    echo "  remembered path: ${running_appimage:-<none>}" >&2
    echo "  newest build:    ${newest_built:-<none>}" >&2
    exit 1
  fi

  echo "Launching $launch_path"
  echo "Log: $app_log"
  # The lock fd must not leak into the long-lived AppImage process, otherwise
  # every later rebuild sees a stale lock held by the running app.
  setsid -f -- bash -c 'exec 9>&-; exec "$1"' _ "$launch_path" >"$app_log" 2>&1 </dev/null
) 
