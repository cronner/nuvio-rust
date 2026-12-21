#!/usr/bin/env bash
set -euo pipefail
log=$(mktemp)
trap 'rm -f "$log"' EXIT

for delay in 30 90 0; do
  if cargo tauri android build --apk "$@" 2>&1 | tee "$log"; then
    exit 0
  else
    status=$?
  fi
  if (( delay == 0 )) || ! grep -Eq 'Received status code 429|HTTP 429' "$log"; then
    exit "$status"
  fi
  echo "Gradle recebeu HTTP 429. Nova tentativa em ${delay}s."
  sleep "$delay"
done
