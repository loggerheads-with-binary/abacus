#!/usr/bin/env bash
# Builds a self-contained, deployable folder:
#
#   build/
#     abacus            release binary
#     run.sh            starts the API (+ dashboard and docs via miniserve if installed)
#     .env              configuration (created once, never overwritten)
#     data/abacus.db    libSQL file with the schema applied (created once, never overwritten)
#     ui/  site/        static dashboard and docs/landing site
#     init.sql migrations/ scripts/migrate.sh   to bring an existing database up to date on the target
#
# Cross-compile for the target machine with TARGET, e.g. TARGET=x86_64-unknown-linux-gnu scripts/build.sh
# (needs that rust target and a linker for it). Or build the Docker images, which are always Linux.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
OUT=${OUT:-$ROOT/build}

[ -f .env ] || cp .env.example .env
set -a; . ./.env; set +a

echo "==> backend"
cargo build --release ${TARGET:+--target "$TARGET"} ${FEATURES:+--features "$FEATURES"}
BIN="${CARGO_TARGET_DIR:-$ROOT/target}${TARGET:+/$TARGET}/release/abacus"

# Front-ends are built in a temp copy: npm needs chmod, which some mounted volumes refuse.
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
for d in ui site; do
  rsync -a --exclude node_modules --exclude dist --exclude .next --exclude out --exclude .generated --exclude .source "$d/" "$WORK/$d/"
done

echo "==> dashboard"
(cd "$WORK/ui" && npm ci && npm run build)

echo "==> docs site"
# the API reference is generated from openapi.yaml; the API and dashboard URLs are baked into the static site
cp openapi.yaml "$WORK/openapi.yaml"
(cd "$WORK/site" && npm ci && NEXT_PUBLIC_API_URL="${ABACUS_PUBLIC_API_URL:-http://localhost:8080}" NEXT_PUBLIC_APP_URL="${ABACUS_RP_ORIGIN:-http://localhost:5173}" npm run build)

echo "==> assembling $OUT"
mkdir -p "$OUT/data" "$OUT/scripts"
rm -rf "$OUT/ui" "$OUT/site" "$OUT/migrations"
install -m 755 "$BIN" "$OUT/abacus"
cp -R "$WORK/ui/dist" "$OUT/ui"
cp -R "$WORK/site/out" "$OUT/site"
cp -R migrations "$OUT/migrations"
cp init.sql "$OUT/init.sql"
install -m 755 scripts/migrate.sh "$OUT/scripts/migrate.sh"
install -m 755 deploy/run.sh "$OUT/run.sh"

# runtime config the dashboard reads on load: change it later without rebuilding
cat > "$OUT/ui/config.json" <<EOF
{ "apiUrl": "${ABACUS_PUBLIC_API_URL:-http://localhost:8080}", "docsUrl": "${ABACUS_PUBLIC_DOCS_URL:-http://localhost:4321}" }
EOF

[ -f "$OUT/.env" ] || cp .env "$OUT/.env"

if [ ! -f "$OUT/data/abacus.db" ]; then
  if command -v sqlite3 >/dev/null 2>&1; then
    (cd "$OUT" && scripts/migrate.sh data/abacus.db)
  else
    echo "WARNING: sqlite3 not found, so data/abacus.db was not created. Run scripts/migrate.sh on the target." >&2
  fi
fi

echo
echo "Done. Deploy the folder, edit $OUT/.env, then run ./run.sh"
echo "First login: admin / admin (you are forced to change it)."
