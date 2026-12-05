#!/bin/sh
# The docs site is a static export with two URLs baked in as placeholders at build time. At start, copy the pristine
# site to /srv, swap the placeholders for this deployment's URLs and write /config.json, then serve it.
# Re-running from a pristine copy means a changed .env takes effect on the next restart.
set -eu
SRC=${SITE_SRC:-/site}
DEST=${SITE_DEST:-/srv}
API=${ABACUS_PUBLIC_API_URL:-http://localhost:8080}
APP=${ABACUS_PUBLIC_APP_URL:-${ABACUS_RP_ORIGIN:-http://localhost:5173}}
API=${API%/}
APP=${APP%/}
mkdir -p "$DEST"
rm -rf "${DEST:?}"/*
cp -R "$SRC"/. "$DEST"/
# sed-safe replacement text; also the JSON-escaped form (http:\/\/...) that bundled page data may use
esc() { printf %s "$1" | sed 's/[&|\\]/\\&/g'; }
jesc() { printf %s "$1" | sed 's|/|\\\\/|g; s/[&|]/\\&/g'; }
find "$DEST" -type f \( -name '*.html' -o -name '*.js' -o -name '*.json' -o -name '*.txt' -o -name '*.yaml' -o -name '*.xml' \) | while read -r f; do
  sed -e "s|http://abacus-api\.placeholder\.invalid|$(esc "$API")|g" \
      -e "s|http://abacus-app\.placeholder\.invalid|$(esc "$APP")|g" \
      -e "s|http:\\\\/\\\\/abacus-api\.placeholder\.invalid|$(jesc "$API")|g" \
      -e "s|http:\\\\/\\\\/abacus-app\.placeholder\.invalid|$(jesc "$APP")|g" "$f" > "$f.tmp" && mv "$f.tmp" "$f"
done
cat > "$DEST/config.json" <<JSON
{ "apiUrl": "$API", "appUrl": "$APP" }
JSON
exec ${MINISERVE:-/app/miniserve} --index index.html -i 0.0.0.0 -p "${PORT:-8080}" "$DEST"
