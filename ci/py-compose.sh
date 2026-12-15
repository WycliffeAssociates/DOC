#!/usr/bin/env bash
# `docker compose` for DOC's Python stack (the baseline the comparison jobs run the Rust stack against). Run it from the repository root, after
# `bash ci/fetch-python-platform.sh` has put DOC's Python platform in python-platform/. It names the project `doc` (the container names `doc-api-1`,
# `doc-worker-1` the reports and the memory table expect), takes DOC's own `.env` and relative paths from python-platform/, and starts the list of
# compose files with DOC's own docker-compose.yml; the caller adds the rest, for example:
#   bash ci/py-compose.sh -f python-platform/docker-compose.api-test.yml -f ci/docker-compose.doc-baseline.yml run --rm -T test-runner
# A path inside an overlay file (a volume's source) is relative to python-platform/, so the overlays in ci/ say `../ci/...` and `../e2e-results`.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[ -f "$root/python-platform/docker-compose.yml" ] || { echo "py-compose.sh: python-platform/ is missing: run bash ci/fetch-python-platform.sh first" >&2; exit 2; }
cd "$root"
exec docker compose -p doc --project-directory python-platform -f python-platform/docker-compose.yml "$@"
