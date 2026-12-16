#!/usr/bin/env bash
# Checks that the three checked-in OpenAPI documents are what the code generates: contract/openapi.json (DOC's own API, `doc-jobd print-openapi`),
# contract/passages-openapi.json (`print-passages-openapi`) and contract/stet-openapi.json (`print-stet-openapi`). A route, a schema or a description changed
# in the code without regenerating the file fails here, with the diff and the command that regenerates it. The documents are compared as JSON (keys sorted), so
# only a difference of content counts, not the layout of the file.
#
#     bash ci/check_contract_openapi.sh              generate with cargo (the product build of doc-jobd) and compare
#     bash ci/check_contract_openapi.sh --self-test  prove the comparison itself: an identical copy passes, a changed one fails (needs only jq)
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/contract-openapi.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

# same CHECKED GENERATED NAME: 0 when the two documents have the same content, 1 (with the diff on stderr) when not
same() {
  checked=$1 generated=$2 name=$3
  jq -S . "$checked" > "$tmp/checked.sorted"
  jq -S . "$generated" > "$tmp/generated.sorted"
  if diff -u --label "$name (checked in)" --label "$name (generated)" "$tmp/checked.sorted" "$tmp/generated.sorted" > "$tmp/diff" 2>&1; then
    return 0
  fi
  head -80 "$tmp/diff" >&2
  return 1
}

if [ "${1-}" = "--self-test" ]; then
  printf '{"openapi":"3.1.0","paths":{"/a":{"get":{}}}}\n' > "$tmp/base.json"
  # the same content in another layout and key order is the same document
  printf '{\n  "paths": {"/a": {"get": {}}},\n  "openapi": "3.1.0"\n}' > "$tmp/relaid.json"
  # one more route is a different document
  printf '{"openapi":"3.1.0","paths":{"/a":{"get":{}},"/b":{"get":{}}}}\n' > "$tmp/stale.json"
  same "$tmp/base.json" "$tmp/relaid.json" self-test 2> /dev/null || { echo "self-test: an identical document was reported as different" >&2; exit 1; }
  if same "$tmp/stale.json" "$tmp/base.json" self-test 2> /dev/null; then
    echo "self-test: a stale document was reported as current" >&2
    exit 1
  fi
  echo "self-test ok"
  exit 0
fi

command -v jq > /dev/null || { echo "jq is needed" >&2; exit 2; }
cd "$root"
# print-openapi reads the shell configuration (the catalogue URL is required, and is not contacted); the other two documents are static
export DATA_API_URL=${DATA_API_URL:-http://127.0.0.1:9}
status=0
for pair in "openapi.json:print-openapi" "passages-openapi.json:print-passages-openapi" "stet-openapi.json:print-stet-openapi"; do
  file=${pair%%:*} cmd=${pair##*:}
  cargo run --quiet --locked -p doc-jobd -- "$cmd" > "$tmp/$file"
  if same "contract/$file" "$tmp/$file" "contract/$file"; then
    echo "contract/$file is current"
  else
    echo "::error file=contract/$file::contract/$file is stale: regenerate it with \`cargo run -p doc-jobd -- $cmd > contract/$file\` and commit it"
    status=1
  fi
done
exit "$status"
