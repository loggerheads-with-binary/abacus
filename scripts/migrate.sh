#!/usr/bin/env sh
# Applies init.sql and migrations/*.sql (in name order) to a SQLite/libSQL file, once each.
# This is the external migration tool: the abacus binary never touches the schema.
#
#   scripts/migrate.sh <db-file> [dir containing init.sql and migrations/]
#
# Applied files are recorded in the schema_migrations table, each inside one transaction.
# Needs the sqlite3 CLI. For a remote libSQL server, run the same files with your own tooling (e.g. turso db shell).
set -eu

DB=${1:?usage: migrate.sh <db-file> [root-dir]}
ROOT=${2:-$(dirname "$0")/..}

mkdir -p "$(dirname "$DB")"
sqlite3 "$DB" "CREATE TABLE IF NOT EXISTS schema_migrations (name TEXT PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT (datetime('now')));"

apply() {
  name=$(basename "$1")
  if [ -n "$(sqlite3 "$DB" "SELECT 1 FROM schema_migrations WHERE name = '$name'")" ]; then
    echo "skip   $name"
    return
  fi
  echo "apply  $name"
  { echo "BEGIN;"; cat "$1"; echo; echo "INSERT INTO schema_migrations(name) VALUES ('$name');"; echo "COMMIT;"; } | sqlite3 -bail "$DB"
}

apply "$ROOT/init.sql"
for f in $(ls "$ROOT"/migrations/*.sql 2>/dev/null | sort); do apply "$f"; done
echo "schema up to date: $DB"
