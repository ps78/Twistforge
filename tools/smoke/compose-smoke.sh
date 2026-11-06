#!/usr/bin/env bash
# Smoke test of the running Compose stack: every seam, from the outside, the way the browser
# uses them. Run after `docker compose up -d`; CI runs it too.
#
#   tools/smoke/compose-smoke.sh [base-url]     (default http://localhost:8080)
#
# Checks: the host answers and reports the solver and the database as reachable; a job posted
# to /api/solve streams to the right answer through host → solver; the solver and the database
# publish no port.
set -euo pipefail

base="${1:-http://localhost:8080}"
fail() { echo "FAIL: $*" >&2; exit 1; }

echo "waiting for $base/api/health ..."
for _ in $(seq 1 60); do
  health="$(curl -fsS "$base/api/health" 2>/dev/null || true)"
  if [[ "$health" == *'"reachable":true'* && "$health" == *'"database":"ok"'* ]]; then
    break
  fi
  sleep 2
done
[[ "$health" == *'"reachable":true'* ]] || fail "solver not reachable through the host: $health"
[[ "$health" == *'"database":"ok"'* ]] || fail "database not reachable from the host: $health"
echo "health: $health"

headers="$(curl -fsSI "$base/")"
grep -qi '^cross-origin-embedder-policy: require-corp' <<<"$headers" || fail "PWA shell is not cross-origin isolated"

# S5: a 5-cycle and a swap generate all 120 permutations of 5 points.
job="$(curl -fsS -X POST "$base/api/solve" -H 'Content-Type: application/json' \
  -d '{"kind":"enumerate","generators":[[1,2,3,4,0],[1,0,2,3,4]]}')"
id="$(sed -E 's/.*"jobId":"([^"]+)".*/\1/' <<<"$job")"
[[ -n "$id" && "$id" != "$job" ]] || fail "no job id in: $job"

events="$(curl -fsS --max-time 30 "$base/api/solve/jobs/$id/events")"
grep -q '^event: done' <<<"$events" || fail "no done event: $events"
grep -q '"order":120' <<<"$events" || fail "wrong answer: $events"
echo "job $id: done, order 120"

# A 3×3×3 solve through host → solver: the M3 solvers on the native engine.
job="$(curl -fsS -X POST "$base/api/solve" -H 'Content-Type: application/json' \
  -d '{"kind":"solve","puzzle":{"family":"cube","size":3},"moves":"R U F2"}')"
id="$(sed -E 's/.*"jobId":"([^"]+)".*/\1/' <<<"$job")"
[[ -n "$id" && "$id" != "$job" ]] || fail "no job id in: $job"
events="$(curl -fsS --max-time 60 "$base/api/solve/jobs/$id/events")"
grep -q '^event: done' <<<"$events" || fail "no done event for the solve: $events"
grep -q '"method":"twoPhase"' <<<"$events" || fail "the solve did not use two-phase: $events"
echo "job $id: solved by two-phase"

# A published port shows as "host:port->port" in `ps`; an exposed-only one as "port/tcp".
# (`docker compose port` is no use here: it exits 0 even for a port that is not published.)
for service in solver db; do
  ports="$(docker compose ps --format '{{.Ports}}' "$service")"
  if [[ "$ports" == *"->"* ]]; then
    fail "$service publishes a port ($ports); it must be reachable only from the host"
  fi
done
echo "solver and db publish no ports"
echo "OK"
