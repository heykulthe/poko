#!/usr/bin/env bash
# Poko budget bench: runs an isolated Poko (its own config/cache/socket, no
# global hotkeys, so it never touches your real one) through a scripted
# session and checks the budget: average CPU <= MAX_CPU % of one core and
# peak RSS <= MAX_RSS_MB.
#
#   tools/bench.sh                       # bench target/release/poko, 30 s per phase
#   tools/bench.sh path/to/poko          # bench another binary
#   PHASE_SECS=90 tools/bench.sh         # longer phases (10 min total ≈ 100)
#
# Exit code 0 = within budget, 1 = over budget, 2 = could not run.
set -euo pipefail

BIN="${1:-target/release/poko}"
PHASE_SECS="${PHASE_SECS:-30}"
MAX_CPU="${MAX_CPU:-2.5}"
MAX_RSS_MB="${MAX_RSS_MB:-100}"

[[ -x "$BIN" ]] || { echo "bench: no binary at $BIN (cargo build --release first)"; exit 2; }
BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"

SANDBOX="$(mktemp -d -t poko-bench.XXXXXX)"
export XDG_RUNTIME_DIR="$SANDBOX/run" XDG_CONFIG_HOME="$SANDBOX/config" XDG_CACHE_HOME="$SANDBOX/cache"
mkdir -p "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME/poko" "$XDG_CACHE_HOME"
chmod 700 "$XDG_RUNTIME_DIR"
printf 'hotkeys = false\n' > "$XDG_CONFIG_HOME/poko/config.txt"

"$BIN" >"$SANDBOX/poko.log" 2>&1 &
PID=$!
cleanup() { kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; rm -rf "$SANDBOX"; }
trap cleanup EXIT
sleep 2
kill -0 "$PID" 2>/dev/null || { echo "bench: poko exited at startup:"; cat "$SANDBOX/poko.log"; exit 2; }

OS="$(uname -s)"
TCK="$(getconf CLK_TCK 2>/dev/null || echo 100)"

# cpu seconds used so far by the process
cpu_secs() {
  if [[ "$OS" == "Linux" ]]; then
    # fields after the ")" of the comm: utime is 12th, stime 13th
    awk -v t="$TCK" '{ sub(/.*\) /, ""); print ($12 + $13) / t }' "/proc/$PID/stat"
  else
    ps -o time= -p "$PID" | awk -F'[:.]' '{ n = NF; s = $(n-1) + $(n) / 100; if (n >= 3) s += $(n-2) * 60; if (n >= 4) s += $(n-3) * 3600; print s }'
  fi
}
rss_mb() {
  if [[ "$OS" == "Linux" ]]; then
    awk '/^VmHWM/ { printf "%.1f", $2 / 1024 }' "/proc/$PID/status"
  else
    ps -o rss= -p "$PID" | awk '{ printf "%.1f", $1 / 1024 }'
  fi
}
poko() { "$BIN" "$@" >/dev/null 2>&1 || true; }

declare -a NAMES=() CPUS=()
phase() {
  local name="$1"; shift
  "$@"
  local c0 t0 c1 t1
  c0="$(cpu_secs)"; t0="$(date +%s.%N)"
  sleep "$PHASE_SECS"
  c1="$(cpu_secs)"; t1="$(date +%s.%N)"
  local pct
  pct="$(awk -v a="$c0" -v b="$c1" -v s="$t0" -v e="$t1" 'BEGIN { printf "%.2f", (b - a) / (e - s) * 100 }')"
  NAMES+=("$name"); CPUS+=("$pct")
  printf '  %-22s %6s %% cpu   peak rss %s MB\n' "$name" "$pct" "$(rss_mb)"
}

echo "bench: $BIN  ($PHASE_SECS s per phase, budget ${MAX_CPU}% cpu, ${MAX_RSS_MB} MB)"
phase "idle"            true
phase "talking"         poko say "benchmark time"
phase "dance"           poko tell dance
phase "yarn play"       poko do yarn
phase "zoomies"         poko tell zoomies
phase "panel open"      poko panel
phase "nap"             poko tell nap

AVG="$(printf '%s\n' "${CPUS[@]}" | awk '{ s += $1 } END { printf "%.2f", s / NR }')"
PEAK="$(rss_mb)"
echo "bench: average ${AVG}% cpu, peak rss ${PEAK} MB"
if awk -v a="$AVG" -v m="$MAX_CPU" -v r="$PEAK" -v mr="$MAX_RSS_MB" 'BEGIN { exit !(a <= m && r <= mr) }'; then
  echo "bench: within budget ✓"
else
  echo "bench: OVER BUDGET ✗"
  exit 1
fi
