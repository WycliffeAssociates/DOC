#!/usr/bin/env bash
# Review mode: the gateway refuses it on the production site. Runs the gateway image as it is (containers/gateway/default.conf, no setting, no extra file: every host runs this same file)
# and checks, by the Host and Origin a request carries, that a review address and the review routes are answered 404 for the production host (doc.bibleineverylanguage.org) and
# not for any other host (the pre-production site, localhost, a look-alike name, a name that starts or ends with it), while every ordinary address of the production host still passes through to the upstream
# (here there is none, so it answers 502, not 404). The platform's own settings are not involved: no API runs in this check. The container is removed at the end.
set -euo pipefail
image="${GATEWAY_IMAGE:-wycliffeassociates/doc-rs-gateway:local}"
trap 'docker rm -f gw-review-test >/dev/null 2>&1 || true' EXIT
docker run -d --name gw-review-test -p 15005:5005 -p 18001:8001 "$image" >/dev/null
for _ in $(seq 1 30); do
  if curl -fsS -o /dev/null http://127.0.0.1:18001/gateway/health 2>/dev/null; then break; fi
  sleep 1
done
prod=doc.bibleineverylanguage.org
fail=0
# expect <404|not404> <port> <path-and-query> [curl header ...]
expect() {
  want="$1"; port="$2"; path="$3"; shift 3
  hdrs=(); for h in "$@"; do hdrs+=(-H "$h"); done
  got="$(curl -s -o /dev/null -w '%{http_code}' "${hdrs[@]}" "http://127.0.0.1:${port}${path}")"
  if { [ "$want" = 404 ] && [ "$got" != 404 ]; } || { [ "$want" = not404 ] && [ "$got" = 404 ]; }; then echo "FAIL ${port}${path} [$*] -> $got (wanted: $want)"; fail=1; else echo "ok   ${port}${path} [$*] -> $got (wanted: $want)"; fi
}
# the production page's address (Host), the three apps
expect 404 18001 '/?review=fr'                                   "Host: $prod"
expect 404 18001 '/passages/language?review=fr'                  "Host: $prod"
expect 404 18001 '/stet/source_languages?lang=x&review=nl'       "Host: $prod"
expect 404 18001 '/?x=1&review=fr'                               "Host: $prod:443"
expect 404 18001 '/?review=fr'                                   "Host: DOC.BibleInEveryLanguage.org"
expect 404 18001 '/?review=fr'                                   "Host: $prod."
expect 404 18001 '/passages/language?review=fr'                  "Host: $prod.:443"
# the production page's calls to the API (Origin), and a request to the API that names the production host
expect 404 15005 '/l10n/review/status'                           "Origin: https://$prod"
expect 404 15005 '/l10n/review/words/fr'                         "Origin: https://$prod"
expect 404 15005 '/l10n/review/status'                           "Origin: https://$prod:8443"
expect 404 15005 '/l10n/review/status'                           "Host: $prod"
expect 404 15005 '/l10n/review/status'                           "Origin: https://$prod."
expect 404 15005 '/l10n/review/status'                           "Origin: HTTPS://DOC.BibleInEveryLanguage.org"
expect 404 15005 '/l10n/review/words/fr?review=fr'               "Origin: https://$prod"
# the production site's ordinary addresses pass through (502: no upstream in this check)
expect not404 18001 '/'                                          "Host: $prod"
expect not404 18001 '/passages/language'                         "Host: $prod"
expect not404 18001 '/?review='                                  "Host: $prod"
expect not404 18001 '/gateway/health'                            "Host: $prod"
expect not404 15005 '/l10n/web/languages'                        "Origin: https://$prod"
expect not404 15005 '/gateway/health'                            "Host: $prod"
# every other host is the platform's own decision (DOC_REVIEW_MODE, DOC_REVIEW_DENY_HOSTS): the gateway does not refuse
expect not404 18001 '/?review=fr'                                "Host: doc-dev.walink.org"
expect not404 18001 '/passages/language?review=fr'               "Host: doc-dev.walink.org"
expect not404 15005 '/l10n/review/status'                        "Origin: https://doc-dev.walink.org"
expect not404 15005 '/l10n/review/words/fr'                      "Origin: https://doc-dev.walink.org"
expect not404 18001 '/?review=fr'                                "Host: localhost:8001"
expect not404 15005 '/l10n/review/status'                        "Origin: http://localhost:8001"
expect not404 18001 '/?review=fr'                                "Host: $prod.attacker.net"
expect not404 18001 '/?review=fr'                                "Host: $prod.example.net"
expect not404 18001 '/passages/language?review=fr'               "Host: $prod.example.net:8001"
expect not404 18001 '/?review=fr'                                "Host: not-$prod"
expect not404 18001 '/?review=fr'                                "Host: x$prod"
expect not404 18001 '/?review=fr'                                "Host: bibleineverylanguage.org"
expect not404 15005 '/l10n/review/status'                        "Origin: https://$prod.example.net"
expect not404 15005 '/l10n/review/words/fr'                      "Origin: https://$prod.attacker.net:8443"
expect not404 15005 '/l10n/review/status'                        "Origin: https://not-$prod"
# the refusal is an empty 404, like the platform's own answer
for u in "http://127.0.0.1:15005/l10n/review/status" "http://127.0.0.1:18001/?review=fr"; do
  n="$(curl -s -H "Host: $prod" -H "Origin: https://$prod" "$u" | wc -c)"
  if [ "$n" != 0 ]; then echo "FAIL $u: the refusal has a body of $n bytes"; fail=1; else echo "ok   $u: the refusal has no body"; fi
done
exit "$fail"
