#!/bin/sh
# Backs up the account service's database: a consistent copy while the service runs (SQLite's VACUUM INTO), kept
# for N days, optionally encrypted with `age` so that it can be stored off the machine.
#
#   deploy/core/backup.sh                      from cron or a systemd timer, on the machine that runs compose
#   SID_BACKUP_DIR=/var/backups/sid SID_BACKUP_DAYS=14 SID_BACKUP_AGE_RECIPIENT=age1... deploy/core/backup.sh
#
# What a backup holds: emails, device names, ciphertext of every synced record, wrapped keys. Never a password,
# a recovery key, an account key or anything readable (docs/security.md). Treat it like the database itself.
#
# Restore: stop the service, put the file at /data/sid.db in the volume (`age -d` first when encrypted), start it.

set -eu

dir="${SID_BACKUP_DIR:-./backups}"
days="${SID_BACKUP_DAYS:-14}"
compose="${SID_COMPOSE_FILE:-$(dirname "$0")/compose.yml}"
service="${SID_COMPOSE_SERVICE:-sid-server}"
stamp="$(date -u +%Y%m%dT%H%M%SZ)"
name="sid-$stamp.db"

mkdir -p "$dir"
umask 077

# The copy is made inside the container (where the database is) and streamed out.
docker compose -f "$compose" exec -T "$service" sh -c "rm -f /tmp/backup.db && sid-server backup /tmp/backup.db >/dev/null && cat /tmp/backup.db && rm -f /tmp/backup.db" >"$dir/$name"

if [ -n "${SID_BACKUP_AGE_RECIPIENT:-}" ]; then
    age -r "$SID_BACKUP_AGE_RECIPIENT" -o "$dir/$name.age" "$dir/$name"
    rm -f "$dir/$name"
    name="$name.age"
fi

# Keep the last N days.
find "$dir" -name 'sid-*.db*' -type f -mtime "+$days" -exec rm -f {} +

echo "wrote $dir/$name"
