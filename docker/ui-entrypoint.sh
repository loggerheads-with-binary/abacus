#!/bin/sh
# Writes the dashboard's runtime config from the container environment, then serves it (SPA fallback to index.html).
# ABACUS_UI_BASE_PATH (e.g. /frontend) serves the dashboard under that path prefix; empty = at the root.
set -eu
p=$(printf %s "${ABACUS_UI_BASE_PATH:-}" | sed 's|^/*||; s|/*$||')
case "$p" in *[!A-Za-z0-9._/~-]*) echo "ABACUS_UI_BASE_PATH has unsupported characters: $p" >&2; exit 1 ;; esac
cat > /srv/config.json <<JSON
{ "apiUrl": "${ABACUS_PUBLIC_API_URL:-http://localhost:8080}", "docsUrl": "${ABACUS_PUBLIC_DOCS_URL:-http://localhost:4321}" }
JSON
sed -i "s|<base href=\"[^\"]*\" />|<base href=\"${p:+/$p}/\" />|" /srv/index.html
exec /app/miniserve --spa --index index.html ${p:+--route-prefix "/$p"} -i 0.0.0.0 -p "${PORT:-8080}" /srv
