#!/usr/bin/env bash
# Starts a built sid-server with throwaway settings and checks that it comes up and answers.
# `cargo test` proves the code; this proves the binary that would be shipped can start from environment settings alone.
# Usage: smoke-test.sh path/to/sid-server
set -euo pipefail

bin=${1:?usage: smoke-test.sh path/to/sid-server}
port=18787
base="http://127.0.0.1:$port"
work=$(mktemp -d)
log="$work/server.log"
pid=""

cleanup() {
    if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi
    rm -rf "$work"
}
trap cleanup EXIT

fail() {
    echo "smoke test failed: $1" >&2
    echo "--- server log:" >&2
    cat "$log" >&2 || true
    exit 1
}

seed=$("$bin" keygen | sed -n 's/^SID_TOKEN_SEED=//p')
[ -n "$seed" ] || { echo "smoke test failed: keygen printed no seed" >&2; exit 1; }

SID_TOKEN_SEED="$seed" \
SID_BIND="127.0.0.1:$port" \
SID_DATABASE_URL="sqlite://$work/sid.db" \
SID_PUBLIC_URL="$base" \
    "$bin" serve >"$log" 2>&1 &
pid=$!

up=""
for _ in $(seq 1 40); do
    kill -0 "$pid" 2>/dev/null || fail "the server exited while starting"
    if curl -fsS --max-time 2 "$base/healthz" >/dev/null 2>&1; then up=yes; break; fi
    sleep 0.5
done
[ -n "$up" ] || fail "/healthz did not answer within 20 seconds"

info=$(curl -fsS --max-time 5 "$base/v1/info") || fail "/v1/info did not answer"
case "$info" in
    *'"'*) ;;
    *) fail "/v1/info did not return JSON: $info" ;;
esac

# An unknown path must be the service's own JSON 404 (the same behavior nginx proxies in production).
code=$(curl -s -o /dev/null -w '%{http_code}' --max-time 5 "$base/v1/no-such-route")
[ "$code" = "404" ] || fail "an unknown /v1 path answered $code, expected 404"

# It must stop cleanly when asked (systemd sends SIGTERM on every deploy).
kill -TERM "$pid"
wait "$pid" 2>/dev/null && status=0 || status=$?
pid=""
[ "$status" = "0" ] || [ "$status" = "143" ] || fail "the server stopped with status $status after SIGTERM"

echo "smoke test passed: $("$bin" version)"
