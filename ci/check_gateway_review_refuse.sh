#!/usr/bin/env bash
# Review mode (a spike): the production gateway's second layer. Runs the gateway image with containers/gateway/review-refuse.conf included in its API (:5005) and UI edge (:8001)
# servers, and checks that a review address and the review routes are refused (404) by the gateway itself, while every ordinary address passes through to the upstream
# (here there is none, so it answers 502, not 404). Nothing is deployed; the container is removed at the end.
set -euo pipefail
image="${GATEWAY_IMAGE:-doc-rs/gateway:local}"
work="$(mktemp -d)"
trap 'docker rm -f gw-review-test >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
sed 's|^\(\s*\)server_tokens off;|\1server_tokens off;\n\1include /etc/nginx/review-refuse.conf;|' containers/gateway/default.conf > "$work/default.conf"
grep -c 'review-refuse.conf' "$work/default.conf"
docker run -d --name gw-review-test -p 15005:5005 -p 18001:8001 \
  -v "$work/default.conf:/etc/nginx/conf.d/default.conf:ro" -v "$PWD/containers/gateway/review-refuse.conf:/etc/nginx/review-refuse.conf:ro" "$image" >/dev/null
for _ in $(seq 1 30); do
  if curl -fsS -o /dev/null http://127.0.0.1:18001/gateway/health 2>/dev/null; then break; fi
  sleep 1
done
code() { curl -s -o /dev/null -w '%{http_code}' "$1"; }
fail=0
expect() { # expected-is-404 (yes|no) url
  got="$(code "$2")"
  if { [ "$1" = yes ] && [ "$got" != 404 ]; } || { [ "$1" = no ] && [ "$got" = 404 ]; }; then echo "FAIL $2 -> $got (404 expected: $1)"; fail=1; else echo "ok   $2 -> $got (404 expected: $1)"; fi
}
expect yes 'http://127.0.0.1:18001/?review=fr'
expect yes 'http://127.0.0.1:18001/passages/language?review=fr'
expect yes 'http://127.0.0.1:18001/stet/source_languages?lang=x&review=nl'
expect yes 'http://127.0.0.1:15005/l10n/review/status'
expect yes 'http://127.0.0.1:15005/l10n/review/words/fr'
expect no  'http://127.0.0.1:18001/'
expect no  'http://127.0.0.1:18001/passages/language'
expect no  'http://127.0.0.1:18001/?review='
expect no  'http://127.0.0.1:15005/l10n/web/languages'
exit "$fail"
