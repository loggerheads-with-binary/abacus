#!/usr/bin/env sh
# Starts abacus from this folder: the API, plus the dashboard and docs through miniserve when it is installed.
cd "$(dirname "$0")" || exit 1
set -a
. ./.env
set +a

trap 'kill 0' INT TERM

# Bundled Redis for the flag cache: only when enabled with no ABACUS_REDIS_URL, and only if redis-server is installed.
case "$(printf %s "${ABACUS_ENABLE_REDIS:-false}" | tr '[:upper:]' '[:lower:]')" in
  1|true|yes|on)
    if [ -z "${ABACUS_REDIS_URL:-}" ]; then
      if command -v redis-server >/dev/null 2>&1; then
        redis-server --port 6379 --save "" --appendonly no --daemonize no >/dev/null &
      else
        echo "ABACUS_ENABLE_REDIS is on but redis-server is not installed and no ABACUS_REDIS_URL is set; the API will exit." >&2
      fi
    fi
    ;;
esac

./abacus &

if command -v miniserve >/dev/null 2>&1; then
  miniserve --spa --index index.html -i 0.0.0.0 -p "${UI_PORT:-5173}" ui &
  miniserve --index index.html -i 0.0.0.0 -p "${DOCS_PORT:-4321}" site &
else
  echo "miniserve not found. Serve ./ui (single-page-app fallback to index.html) and ./site with any static server." >&2
fi
wait
