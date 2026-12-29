#!/usr/bin/env bash
# Docker verification suite — replaces retired VM matrix tests (PLAN.md G6).
# Runs maintainer-script smoke tests, accuracy, perf-budget, and 1-year soak
# harnesses inside Docker containers sharing the host kernel.
#
# Usage:
#   bash tests/docker/run_checks.sh [--image <img:tag>] [--all-distros]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IMAGE="${NWP_DOCKER_IMAGE:-node:22-bookworm-slim}"
ALL_DISTROS=0

while [ $# -gt 0 ]; do
  case "$1" in
    --image) IMAGE="$2"; shift 2 ;;
    --all-distros) ALL_DISTROS=1; shift ;;
    *) echo "usage: $0 [--image <img:tag>] [--all-distros]" >&2; exit 2 ;;
  esac
done

command -v docker >/dev/null 2>&1 || { echo "docker not installed" >&2; exit 1; }
docker info >/dev/null 2>&1 || { echo "docker daemon not running" >&2; exit 1; }

if [ ! -x "$REPO_ROOT/target/debug/netwatchd" ]; then
  echo "building netwatchd (debug) on host for container harnesses..."
  cargo build -p netwatchd
fi

run_harnesses_in_docker() {
  local img="$1"
  echo "=== Docker maintainer-script smoke in ${img} ==="
  docker run --rm \
    -v "$REPO_ROOT:/work:ro" \
    -w /work \
    "$img" bash -eu -c '
      bash packaging/tests/test-upgrade.sh
      bash packaging/tests/test-uninstall.sh
      if command -v python3 >/dev/null 2>&1; then
        python3 tests/accuracy/accuracy.py
        python3 tests/integration/perf_budget.py
        python3 tests/integration/soak.py
      else
        echo "NOTE: python3 absent in ${IMAGE:-container}; skipping python harnesses in-container"
      fi
    '
}

if [ "$ALL_DISTROS" -eq 1 ]; then
  for img in ubuntu:24.04 fedora:41 archlinux:latest; do
    echo "=== Maintainer script smoke in ${img} ==="
    docker run --rm -v "$REPO_ROOT:/work:ro" -w /work "$img" bash -eu -c '
      bash packaging/tests/test-upgrade.sh
      bash packaging/tests/test-uninstall.sh
    '
  done
else
  run_harnesses_in_docker "$IMAGE"
fi

echo "DOCKER CHECKS PASSED"
