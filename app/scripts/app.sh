#!/usr/bin/env bash
# Builds the app with its Chromium page, and runs it.
#
# Usage, from anywhere: app/scripts/app.sh [build | run] [app arguments…]
#   (nothing)  builds, then runs
#   build      builds only
#   run        runs the last build
#   CEF_PATH   the CEF SDK (default ~/.cache/rubric/cef-158.0.7)
#
# App arguments go to the app, for example `--stub` or a post to open.
set -eu

repo=$(cd "$(dirname "$0")/../.." && pwd)
export CEF_PATH=${CEF_PATH:-$HOME/.cache/rubric/cef-158.0.7}
app=$repo/app/target/release/rubric-app

build() {
  [ -d "$CEF_PATH" ] || { echo "app: no CEF SDK at $CEF_PATH" >&2; exit 1; }
  (cd "$repo/app" && cargo build --release -p rubric-app -p rubric-page-helper --features rubric-app/chromium)
}

case ${1:-} in
  build) build ;;
  run) shift; exec "$app" "$@" ;;
  *) build; exec "$app" "$@" ;;
esac
