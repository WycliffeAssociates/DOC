#!/bin/sh
# One-shot start-up step of the compose stack (service `redis-secret-init`): makes the queue store's password available to every container that needs it, so that
# nobody has to set one. It runs before Valkey and the core services start and writes three files into the `redis-secret` volume (mounted read-only everywhere else):
#
#   redis_password         the generated password: 48 hex characters from /dev/urandom, created the first time only and kept (the volume survives `docker compose down`;
#                          `docker compose down -v`, or deleting this file, makes a new one). Not overwritten while it exists.
#   redis_password_in_use  the password every service sends and the health check reads, rewritten (atomically) on every run: DOC_REDIS_PASSWORD when it is set, else the file
#                          that DOC_REDIS_PASSWORD_FILE names on the host (mounted at /override/redis_password), else the generated one. Core services read it through their
#                          own DOC_REDIS_PASSWORD_FILE (the settings reader prefers a *_FILE to the plain variable, so there is exactly one place they look).
#   valkey-auth.conf       `requirepass "<password>"`, included by containers/valkey.conf: the password is not on Valkey's command line, so `ps` in no container shows it.
#
# Each file is written to a temporary name in the same directory and renamed, so a reader does not see a half-written one. The password is not in the output of this
# step, the container's log or any command's arguments (printf is a shell builtin).
#   SECRETS_DIR (default /secrets) and OVERRIDE_FILE (default /override/redis_password) exist so that CI can run this script on a plain directory.
set -eu
umask 022
dir="${SECRETS_DIR:-/secrets}"
override_file="${OVERRIDE_FILE:-/override/redis_password}"

# write_atomic <destination> <mode>: standard input becomes the file
write_atomic() {
  tmp=$(mktemp "$dir/.tmp.XXXXXX")
  if cat >"$tmp" && chmod "$2" "$tmp" && mv -f "$tmp" "$1"; then return 0; fi
  rm -f "$tmp"
  return 1
}

generated="$dir/redis_password"
if [ ! -s "$generated" ]; then
  new=$(head -c 24 /dev/urandom | od -v -A n -t x1 | tr -d ' \n')
  case "$new" in *[!0-9a-f]*) echo "redis-secret-init: the random source gave something that is not hex" >&2; exit 1 ;; esac
  [ "${#new}" -eq 48 ] || { echo "redis-secret-init: the random source gave ${#new} hex characters, 48 were needed" >&2; exit 1; }
  printf '%s' "$new" | write_atomic "$generated" 0444
  unset new
  echo "redis-secret-init: generated the queue store's password (kept in the redis-secret volume)"
fi

if [ -n "${DOC_REDIS_PASSWORD:-}" ]; then
  password="$DOC_REDIS_PASSWORD"; source_of=DOC_REDIS_PASSWORD
elif [ -f "$override_file" ] && [ -s "$override_file" ]; then
  password=$(tr -d '\r\n' <"$override_file"); source_of=DOC_REDIS_PASSWORD_FILE
else
  password=$(cat "$generated"); source_of="the generated password"
fi
[ -n "$password" ] || { echo "redis-secret-init: the queue store's password is empty" >&2; exit 1; }

printf '%s' "$password" | write_atomic "$dir/redis_password_in_use" 0444
# Valkey reads a double-quoted string: a backslash and a double quote inside it are escaped
escaped=$(printf '%s' "$password" | sed 's/[\\"]/\\&/g')
printf 'requirepass "%s"\n' "$escaped" | write_atomic "$dir/valkey-auth.conf" 0444
echo "redis-secret-init: the queue store's password in use comes from $source_of"
