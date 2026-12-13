#!/usr/bin/env bash
# What stays resident once a thread pool has gone idle? (bench/rss-idle.c)
#
# With mimalloc and rsalloc's `throughput` defaults, scheduled purges wait
# for collection. Without one, expect `idle` to stay near `pool gone`.
# `balanced` requests immediate purges for pages empty at thread exit and
# checks for expired ranges on arena frees and about one in 16 slow-path
# allocations. `rs-delay0` sets `purge_delay` to zero to purge eligible
# pages on release. Compare `tasks/s` and CPU time per task (user + system).
#
# PARK=1 blocks the pool threads, so `pool gone` measures the parked pool.
# PARK=2 also has each thread call mi_collect(true) before parking if
# available. RSS_IDLE_PURGER_MS=<n> adds a thread that calls
# mi_collect(false) every n ms when available and n > 0.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
RS="${RS_OVERRIDE_LIB:-$HOME/rs_target/release/librsalloc_override.so}"
MI="${MI_ORACLE_LIB:-$root/oracle/out/linux/mi/libmimalloc.so}"
JE="${JEMALLOC_LIB:-/usr/lib/x86_64-linux-gnu/libjemalloc.so.2}"
BIN="${TMPDIR:-/tmp}/rs_rss_idle.$$"
SECS="${SECS:-5}"
IDLE="${IDLE:-6}"
PARK="${PARK:-0}"

gcc -O2 -o "$BIN" "$root/bench/rss-idle.c" -lpthread || exit 1
trap 'rm -f "$BIN"' EXIT

row() { # label, pool, preload, extra env...
    local label="$1" n="$2" pre="$3"; shift 3
    env "$@" ${pre:+LD_PRELOAD="$pre"} "$BIN" "$n" "$SECS" "$IDLE" "$PARK" |
        awk -v l="$label" -v n="$n" -v secs="$SECS" '{
            printf "%-14s %5d %8.1f %10.1f %8.1f", l, n, $1/1024, $2/1024, $3/1024
            if ($4 > 0) printf " %8.1f", $4/1024; else printf " %8s", "-"
            printf " %9.0f %8.2f\n", $5/secs, ($5 > 0 ? $6*1000/$5 : 0) }'
}

printf "%-14s %5s %8s %10s %8s %8s %9s %8s   (MiB; us CPU)\n" \
    allocator pool load "pool gone" idle collect tasks/s us/task
for n in ${POOLS:-16 64 256}; do
    row glibc "$n" ""
    [ -e "$JE" ] && row jemalloc "$n" "$JE"
    row mimalloc "$n" "$MI"
    row rs-balanced "$n" "$RS" RSALLOC_PROFILE=balanced
    row rs-throughput "$n" "$RS" RSALLOC_PROFILE=throughput
    row rs-delay0 "$n" "$RS" RSALLOC_PURGE_DELAY=0
done
