#!/usr/bin/env bash
# Rebuild the Linux RPM with Nexus support and restart a running instance
# launched from this checkout.
#
# By default the build/restart runs in a detached worker, so the caller returns
# immediately. Use --foreground to wait for it.
#
# The package is unpacked into a fresh per-run staging directory and the
# executable listed by the RPM under /usr/bin/ is launched with setsid. The
# launched process session id is recorded so the next rebuild stops only
# processes from that dev session.
#
# Usage:
#   scripts/rebuild-restart-rpm.sh              # background build + restart
#   scripts/rebuild-restart-rpm.sh --foreground # wait for build + restart
#   scripts/rebuild-restart-rpm.sh --no-build   # restart only
#   scripts/rebuild-restart-rpm.sh --status     # show worker status/log
set -euo pipefail

script_path=$(readlink -f -- "${BASH_SOURCE[0]}")
root=$(cd -- "$(dirname -- "$script_path")/.." && pwd -P)
bundle_dir="$root/src-tauri/target/release/bundle/rpm"

set_log_paths() {
  log_dir=$1
  build_log="$log_dir/s2mm-rebuild.log"
  status_file="$log_dir/s2mm-rebuild.status"
  pid_file="$log_dir/s2mm-rebuild.pid"
  lock_file="$log_dir/s2mm-rebuild.lock"
  session_file="$log_dir/s2mm-rebuild.session"
  bin_file="$log_dir/s2mm-rebuild.bin"
  app_log="$log_dir/s2mm-rpm.log"
  stage_prefix="$log_dir/s2mm-rpm-stage"
}
set_log_paths "${XDG_RUNTIME_DIR:-/tmp}"

usage() {
  cat <<'EOF'
Usage: scripts/rebuild-restart-rpm.sh [options]

  --foreground   Build and restart synchronously (default is background).
  --no-build     Skip the build and restart the last staged binary.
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
    set_log_paths /tmp
  fi
  if ! command -v setsid >/dev/null 2>&1; then
    echo "Error: setsid is required for background mode; use --foreground." >&2
    exit 1
  fi

  : > "$build_log"
  S2MM_REBUILD_WORKER=1 setsid -f -- "$script_path" "$@" >>"$build_log" 2>&1 </dev/null
  echo "RPM rebuild started in the background."
  echo "Log: $build_log"
  echo "Status: $status_file"
  echo "Check with: $script_path --status"
  exit 0
fi

# --- Worker ----------------------------------------------------------------
(
  mkdir -p "$log_dir"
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

  proc_session() {
    local pid=$1
    [[ -r /proc/$pid/stat ]] || return 1
    sed -n 's/^.*) [A-Za-z] [^ ]* [^ ]* \([0-9]*\).*$/\1/p' "/proc/$pid/stat" 2>/dev/null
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

  cleanup_staging() {
    local keep=${1:-} dir
    for dir in "$log_dir"/s2mm-rpm-stage.*; do
      [[ -d $dir ]] || continue
      if [[ -n $keep && $dir == "$keep" ]]; then
        continue
      fi
      rm -rf -- "$dir"
    done
  }

  # --- Detect the dev instance from the recorded session id ----------------
  session_id=""
  if [[ -f $session_file ]]; then
    session_id=$(tr -d '[:space:]' < "$session_file" 2>/dev/null || true)
  fi
  session_pids=()
  if [[ $session_id =~ ^[0-9]+$ ]] && ((session_id > 0)); then
    for proc in /proc/[0-9]*; do
      pid=${proc#/proc/}
      is_running "$pid" || continue
      proc_sid=$(proc_session "$pid" || true)
      [[ $proc_sid == "$session_id" ]] || continue
      session_pids+=("$pid")
    done
  fi

  instance_running=0
  if ((${#session_pids[@]} > 0)); then
    instance_running=1
  fi

  if ((instance_running == 1)); then
    echo "Running RPM dev instance detected."
    echo "  session: $session_id"
    echo "  pids: ${session_pids[*]}"
  else
    echo "No RPM dev instance from this checkout is running."
  fi

  # --- Build and extract ---------------------------------------------------
  newest_built=""
  stage_dir=""
  staged_bin=""

  if ((do_build == 1)); then
    echo "Building RPM with --features nexus..."
    if ! (cd "$root" && npx tauri build --features nexus --bundles rpm); then
      echo "Error: RPM build failed; the running instance was left untouched." >&2
      exit 1
    fi

    if [[ -d $bundle_dir ]]; then
      newest_built=$(
        find "$bundle_dir" -maxdepth 1 -type f -name '*.rpm' \
          -printf '%T@ %p\n' 2>/dev/null |
          sort -nr |
          head -n 1 |
          cut -d' ' -f2- || true
      )
    fi
    if [[ -z $newest_built || ! -f $newest_built ]]; then
      echo "Error: build finished but no .rpm was found in $bundle_dir" >&2
      exit 1
    fi

    for tool in rpm rpm2cpio cpio; do
      if ! command -v "$tool" >/dev/null 2>&1; then
        echo "Error: $tool is required to extract the RPM." >&2
        exit 1
      fi
    done

    stage_dir=$(mktemp -d "${stage_prefix}.XXXXXX")
    echo "Extracting $(basename -- "$newest_built") into $stage_dir"
    if ! rpm2cpio "$newest_built" | (cd "$stage_dir" && cpio -idm --quiet); then
      echo "Error: could not extract $newest_built." >&2
      rm -rf -- "$stage_dir"
      exit 1
    fi

    if ! rpm_files=$(rpm -qlp "$newest_built"); then
      echo "Error: could not list files in $newest_built." >&2
      rm -rf -- "$stage_dir"
      exit 1
    fi
    pkg_bin=$(printf '%s\n' "$rpm_files" | awk '/^\/usr\/bin\/[^\/]+$/ { print; exit }')
    if [[ -z $pkg_bin ]]; then
      echo "Error: $newest_built lists no executable under /usr/bin/." >&2
      rm -rf -- "$stage_dir"
      exit 1
    fi
    staged_bin="$stage_dir/${pkg_bin#/}"
    if [[ ! -f $staged_bin || ! -x $staged_bin ]]; then
      echo "Error: extracted binary is missing or not executable: $staged_bin" >&2
      rm -rf -- "$stage_dir"
      exit 1
    fi
    printf '%s\n' "$staged_bin" > "$bin_file"
    echo "Staged binary: $staged_bin"
  fi

  if ((instance_running == 0)); then
    if ((do_build == 1)); then
      echo "Build finished: $newest_built"
      cleanup_staging "$stage_dir"
    else
      echo "Nothing to restart."
    fi
    exit 0
  fi

  # --- Resolve launch path before stopping the running instance ------------
  if ((do_build == 1)); then
    launch_path=$staged_bin
  else
    launch_path=""
    if [[ -f $bin_file ]]; then
      launch_path=$(cat "$bin_file" 2>/dev/null || true)
    fi
    if [[ -z $launch_path || ! -f $launch_path || ! -x $launch_path ]]; then
      echo "Error: --no-build requires a recorded executable staged binary." >&2
      echo "  recorded binary: ${launch_path:-<none>}" >&2
      exit 1
    fi
  fi

  # --- Stop the old dev session --------------------------------------------
  stop_pids "dev session" "${session_pids[@]}"

  # --- Relaunch ------------------------------------------------------------
  if ! command -v setsid >/dev/null 2>&1; then
    echo "Error: setsid is required to launch the extracted binary." >&2
    exit 1
  fi

  echo "Launching $launch_path"
  echo "Log: $app_log"
  rm -f -- "$session_file"
  session_tmp="$session_file.tmp.$$"
  rm -f -- "$session_tmp"
  # The lock fd must not leak into the long-lived app process, otherwise
  # every later rebuild sees a stale lock held by the running app.
  setsid -f -- bash -c 'exec 9>&-; printf "%s\n" "$$" > "$1"; exec "$2"' _ \
    "$session_tmp" "$launch_path" >"$app_log" 2>&1 </dev/null

  new_session=""
  for _ in $(seq 1 50); do
    if [[ -s $session_tmp ]]; then
      new_session=$(tr -d '[:space:]' < "$session_tmp" 2>/dev/null || true)
      [[ -n $new_session ]] && break
    fi
    sleep 0.1
  done
  if [[ $new_session =~ ^[0-9]+$ ]]; then
    mv -f -- "$session_tmp" "$session_file"
    echo "Recorded dev session id: $new_session"
  else
    rm -f -- "$session_tmp"
    echo "Warning: launched process did not report a session id." >&2
  fi

  if ((do_build == 1)); then
    cleanup_staging "$stage_dir"
  else
    cleanup_staging "${launch_path%/*}"
  fi
)
