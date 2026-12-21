#!/usr/bin/env bash
# The queue store's generated password, proved on the real stack. Run in the directory of docker-compose.yml, with the images built or loaded (`--no-build`); it takes
# the stack down WITH its volumes first and unsets DOC_REDIS_PASSWORD and DOC_REDIS_PASSWORD_FILE itself, so the stack it starts is the one a clean checkout starts.
#   OUT=ci-out/generated-password bash ci/generated-password.sh
# Checks, in order (one PASS line each; the first FAIL stops the run, the compose state and the logs are printed):
#   1. `docker compose up -d` with no .env and no DOC_REDIS_PASSWORD starts; redis-secret-init exited 0; the generated password is 48 hex characters
#   2. a document request (docx) goes through the queue end to end
#   3. a client with no password, from a second container on the compose network, gets NOAUTH; a wrong one is refused; the generated one works
#   4. the password is in no process list, no container environment (Valkey, API, workers) and no log
#   5. `docker compose restart valkey`: the password is the same, the queue still answers a document request
#   6. `docker compose down` and `up`: the same password, a key written before is still there, a document request goes through
#   7. DOC_REDIS_PASSWORD set: it replaces the generated one (Valkey, the workers and the API all use it), the generated file is untouched, the old password is refused; unset again: back to the generated one
#   8. DOC_REDIS_PASSWORD_FILE set (a file on the host) replaces it the same way
#   9. the secret volume gone but valkey-data kept: the stack starts with a new password and the store's data is still there; the reverse: the same password and an empty store
#  10. `docker compose down -v`: a new password
# The password is not printed: a line shows the first 8 hex characters of its SHA-256 as the name of a password.
set -uo pipefail
OUT="${OUT:-ci-out/generated-password}"; mkdir -p "$OUT"
API="${API:-http://localhost:5005}"; FILES="${FILES:-http://localhost:8089}"
unset DOC_REDIS_PASSWORD DOC_REDIS_PASSWORD_FILE
PROJECT=doc-rs
NET="${PROJECT}_default"
SECRET_VOLUME="${PROJECT}_redis-secret"
DATA_VOLUME="${PROJECT}_valkey-data"
IMG=$(docker compose config --images | grep '^valkey/valkey:' | head -1)
[ -n "$IMG" ] || { echo "FAIL no valkey image in the compose file"; exit 1; }
SERVICES=(valkey api worker worker-apps gateway)
BOOKS=(jud 3jn 2jn phm tit 2ti col 1th)
book_no=0

fail() { echo "FAIL $*"; docker compose ps -a; docker compose logs --no-color --tail=40 redis-secret-init valkey 2>&1 | sed -E 's/[0-9a-f]{40,}/<hex>/g'; exit 1; }
pass() { echo "PASS $*"; }
name_of() { printf '%s' "$1" | sha256sum | cut -c1-8; }

up() { docker compose up -d --no-build "$@" >"$OUT/up.log" 2>&1 || { cat "$OUT/up.log"; fail "docker compose up failed"; }; bash ci/wait-healthy.sh 300 "${SERVICES[@]}" >"$OUT/wait.log" 2>&1 || { cat "$OUT/wait.log"; fail "the stack did not become healthy"; }; }
# the two files of the secret volume, read without any service (works when the stack is down)
secret_file() { docker run --rm -v "$SECRET_VOLUME":/secrets:ro "$IMG" cat "/secrets/$1" 2>/dev/null; }
cli() { # password, then the valkey-cli arguments; the password goes in REDISCLI_AUTH, not on a command line
  local pw="$1"; shift
  docker run --rm --network "$NET" -e "REDISCLI_AUTH=$pw" "$IMG" valkey-cli -h valkey "$@" 2>&1
}
cli_noauth() { docker run --rm --network "$NET" "$IMG" valkey-cli -h valkey "$@" 2>&1; }  # no REDISCLI_AUTH at all: an empty one would still send AUTH

doc_request() { # book: one docx for a book nobody asked for yet (a repeated request is answered from the output volume and does not reach the queue)
  local book="$1"
  local body="{\"email_address\":null,\"assembly_strategy_kind\":\"lbo\",\"generate_epub\":false,\"tw_mode\":\"link\",\"document_request_source\":\"ui\",\"resource_requests\":[{\"lang_code\":\"en\",\"resource_type\":\"ulb\",\"book_code\":\"$book\"},{\"lang_code\":\"en\",\"resource_type\":\"tn\",\"book_code\":\"$book\"}],\"generate_pdf\":false,\"generate_docx\":true}"
  local id state key deadline resp
  id=$(curl -fsS --max-time 30 -X POST "$API/documents_docx" -H 'content-type: application/json' -d "$body" | python3 -c "import sys,json; print(json.load(sys.stdin)['task_id'])") || return 1
  deadline=$(( $(date +%s) + 300 ))
  while [ "$(date +%s)" -lt "$deadline" ]; do
    resp=$(curl -fsS --max-time 20 "$API/task_status/$id") || { sleep 2; continue; }
    state=$(python3 -c "import sys,json; print(json.loads(sys.argv[1])['state'])" "$resp")
    [ "$state" = FAILURE ] && { echo "the job failed: $resp" | head -c 400; return 1; }
    if [ "$state" = SUCCESS ]; then
      key=$(python3 -c "import sys,json; print(json.loads(sys.argv[1])['result'])" "$resp")
      curl -fsS --max-time 60 -o "$OUT/doc-$book.docx" "$FILES/$key.docx" || return 1
      [ "$(stat -c %s "$OUT/doc-$book.docx")" -ge 5000 ] && [ "$(head -c 2 "$OUT/doc-$book.docx")" = PK ] || return 1
      echo "$book"; return 0
    fi
    sleep 1
  done
  echo "no SUCCESS within 300 s"; return 1
}
document_works() { # label
  local book="${BOOKS[$book_no]}" out; book_no=$((book_no + 1))   # the counter is advanced here, not in the command substitution below (a subshell would lose it)
  [ -n "$book" ] || fail "$1: the list of books for the document requests is used up"
  out=$(doc_request "$book") || fail "$1: a document request for $book did not complete: $out"
  pass "$1: a document request went through the queue end to end (en ulb + tn, $book, docx)"
}

# the password in use by Valkey and by the services: Valkey accepts it, and the API and a worker report a healthy queue (their health answer includes the queue store)
accepts() { # label password
  [ "$(cli "$2" ping)" = PONG ] || fail "$1: Valkey did not accept the password named $(name_of "$2")"
}
refuses() { # label password
  local out; out=$(cli "$2" ping)
  case "$out" in *WRONGPASS*|*"invalid username-password"*|*NOAUTH*|*"not authenticated"*) ;; *) fail "$1: Valkey did not refuse the password named $(name_of "$2"): $out" ;; esac
}

# ---------------------------------------------------------------------------------------------------------------------------------------------
echo "image of the init service and Valkey: $IMG; project $PROJECT; network $NET"
docker compose down -v >/dev/null 2>&1
[ ! -e .env ] || fail "a .env file is in the directory: the test must run as a clean checkout does"

# 1
up
init_id=$(docker compose ps -a -q redis-secret-init | head -1)
[ -n "$init_id" ] || fail "the init service has no container"
[ "$(docker inspect -f '{{.State.Status}} {{.State.ExitCode}}' "$init_id")" = "exited 0" ] || fail "redis-secret-init did not exit with 0: $(docker inspect -f '{{.State.Status}} {{.State.ExitCode}}' "$init_id")"
generated=$(secret_file redis_password); in_use=$(secret_file redis_password_in_use)
[[ "$generated" =~ ^[0-9a-f]{48}$ ]] || fail "the generated password is not 48 hex characters"
[ "$in_use" = "$generated" ] || fail "the password in use is not the generated one"
pass "1: no .env, no DOC_REDIS_PASSWORD: the stack is up; redis-secret-init exited 0; a 48-hex password (named $(name_of "$generated")) was generated and is the one in use"
first_name=$(name_of "$generated")

# 2
document_works "2"

# 3
out=$(cli_noauth ping)
case "$out" in *NOAUTH*|*"Authentication required"*) pass "3a: a client with no password, from a second container on the network, is refused ($(echo "$out" | head -1))" ;; *) fail "3a: a client with no password was not refused: $out" ;; esac
out=$(cli_noauth get docjobs:anything)
case "$out" in *NOAUTH*|*"Authentication required"*) pass "3b: it cannot read keys either" ;; *) fail "3b: a read with no password was not refused: $out" ;; esac
refuses "3c" "not-the-password"; pass "3c: a wrong password is refused"
accepts "3d" "$generated"; pass "3d: the generated password works"

# 4
leaks=0
for svc in valkey api worker worker-apps; do
  docker compose exec -T "$svc" sh -c 'for p in /proc/[0-9]*; do tr "\0" " " < "$p/cmdline" 2>/dev/null; echo; done' >"$OUT/cmdlines-$svc.txt" 2>&1 || fail "cannot list the processes of $svc"
  grep -qF "$generated" "$OUT/cmdlines-$svc.txt" && { echo "the password is in the command line of a process of $svc"; leaks=1; }
  ids=$(docker compose ps -a -q "$svc"); docker inspect "$ids" >"$OUT/inspect-$svc.json"
  grep -qF "$generated" "$OUT/inspect-$svc.json" && { echo "the password is in docker inspect of $svc"; leaks=1; }
done
docker compose logs --no-color >"$OUT/compose-logs-with-password-check.txt" 2>&1
grep -qF "$generated" "$OUT/compose-logs-with-password-check.txt" && { echo "the password is in a log"; leaks=1; }
[ "$leaks" = 0 ] || fail "4: the password appears where it must not"
rm -f "$OUT/compose-logs-with-password-check.txt" "$OUT"/inspect-*.json "$OUT"/cmdlines-*.txt
pass "4: the password is in no process list, no docker inspect (environment) and no log of valkey, api, worker, worker-apps, redis-secret-init"
cli "$generated" set doc:password-test marker >/dev/null; sleep 2

# 5
docker compose restart valkey >/dev/null 2>&1
bash ci/wait-healthy.sh 120 valkey api worker >/dev/null 2>&1 || fail "5: valkey did not become healthy after the restart"
[ "$(secret_file redis_password_in_use)" = "$generated" ] || fail "5: the password changed after docker compose restart valkey"
accepts "5" "$generated"
out=$(cli_noauth ping); case "$out" in *NOAUTH*|*"Authentication required"*) ;; *) fail "5: valkey answers a client with no password after its restart: $out" ;; esac
document_works "5 (after docker compose restart valkey)"
pass "5: the password is unchanged after docker compose restart valkey (still named $(name_of "$generated"))"

# 6
docker compose down >/dev/null 2>&1
[ "$(secret_file redis_password)" = "$generated" ] || fail "6: the generated password changed after docker compose down"
up
[ "$(secret_file redis_password)" = "$generated" ] && [ "$(secret_file redis_password_in_use)" = "$generated" ] || fail "6: the password changed after docker compose down and up"
accepts "6" "$generated"
[ "$(cli "$generated" get doc:password-test)" = marker ] || fail "6: the store's data did not survive docker compose down and up"
document_works "6 (after docker compose down and up)"
pass "6: the password and the store's data are unchanged after docker compose down and up"

# 7
override="override-$(head -c 12 /dev/urandom | od -v -A n -t x1 | tr -d ' \n')"
DOC_REDIS_PASSWORD="$override" up --force-recreate
[ "$(secret_file redis_password_in_use)" = "$override" ] || fail "7: the password in use is not DOC_REDIS_PASSWORD"
[ "$(secret_file redis_password)" = "$generated" ] || fail "7: the generated password was overwritten by the override"
accepts "7" "$override"; refuses "7" "$generated"
out=$(cli_noauth ping); case "$out" in *NOAUTH*|*"Authentication required"*) ;; *) fail "7: valkey answers a client with no password: $out" ;; esac
document_works "7 (the services use DOC_REDIS_PASSWORD)"
pass "7a: DOC_REDIS_PASSWORD replaces the generated password (named $(name_of "$override")); the generated one is kept and now refused"
up --force-recreate
[ "$(secret_file redis_password_in_use)" = "$generated" ] || fail "7: with the override gone the password in use is not the generated one"
accepts "7" "$generated"; refuses "7" "$override"
document_works "7 (back to the generated password)"
pass "7b: with the setting removed (docker compose up -d --force-recreate) the generated password is in use again"

# 8
printf '%s\n' "file-$override" >"$OUT/host-password"
file_pw="file-$override"
DOC_REDIS_PASSWORD_FILE="$PWD/$OUT/host-password" up --force-recreate
[ "$(secret_file redis_password_in_use)" = "$file_pw" ] || fail "8: the password in use is not the one in DOC_REDIS_PASSWORD_FILE"
accepts "8" "$file_pw"; refuses "8" "$generated"
document_works "8 (the services use DOC_REDIS_PASSWORD_FILE)"
pass "8: DOC_REDIS_PASSWORD_FILE replaces the generated password (named $(name_of "$file_pw"))"
rm -f "$OUT/host-password"
up --force-recreate
[ "$(secret_file redis_password_in_use)" = "$generated" ] || fail "8: back to the generated password failed"

# 9
cli "$generated" set doc:password-test marker >/dev/null; sleep 2
docker compose down >/dev/null 2>&1
docker volume rm "$SECRET_VOLUME" >/dev/null || fail "9: cannot remove the secret volume"
up
new=$(secret_file redis_password)
[[ "$new" =~ ^[0-9a-f]{48}$ ]] && [ "$new" != "$generated" ] || fail "9: no new password after the secret volume was removed"
accepts "9" "$new"
[ "$(cli "$new" get doc:password-test)" = marker ] || fail "9: the store's data did not survive its password being replaced"
document_works "9 (secret volume removed, valkey-data kept)"
pass "9a: secret volume removed, valkey-data kept: the stack starts with a new password (named $(name_of "$new")) and the store's data is still there (the password is applied at start-up, not stored in the append-only file)"
kept="$new"
docker compose down >/dev/null 2>&1
docker volume rm "$DATA_VOLUME" >/dev/null || fail "9: cannot remove the data volume"
up
[ "$(secret_file redis_password)" = "$kept" ] || fail "9: the password changed when only valkey-data was removed"
accepts "9" "$kept"
[ -z "$(cli "$kept" get doc:password-test)" ] || fail "9: the store was not empty after its volume was removed"
document_works "9 (valkey-data removed, secret volume kept)"
pass "9b: valkey-data removed, secret volume kept: the stack starts with the same password and an empty store"

# 10
docker compose down -v >/dev/null 2>&1
up
fresh=$(secret_file redis_password)
[[ "$fresh" =~ ^[0-9a-f]{48}$ ]] && [ "$fresh" != "$kept" ] && [ "$fresh" != "$generated" ] || fail "10: docker compose down -v did not give a new password"
accepts "10" "$fresh"
[ -z "$(cli "$fresh" get doc:password-test)" ] || fail "10: the store was not empty after down -v"
pass "10: docker compose down -v: a new password (named $(name_of "$fresh"), the first was $first_name) and an empty store"
echo "ALL PASSED: the queue store's generated password"
