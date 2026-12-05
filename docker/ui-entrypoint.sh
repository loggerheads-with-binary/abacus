#!/bin/sh
# Writes the dashboard's runtime config from the container environment, then serves it (SPA fallback to index.html).
cat > /srv/config.json <<EOF
{ "apiUrl": "${ABACUS_PUBLIC_API_URL:-http://localhost:8080}", "docsUrl": "${ABACUS_PUBLIC_DOCS_URL:-http://localhost:4321}" }
EOF
exec /app/miniserve --spa --index index.html -i 0.0.0.0 -p "${PORT:-8080}" /srv
