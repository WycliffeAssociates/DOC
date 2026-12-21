#!/usr/bin/env bash
# Put DOC's Python platform (the FastAPI + Celery + .NET stack this repository carried before the Rust platform took its place) in ./python-platform.
# CI needs it for the comparisons only: the baseline images and the compose stack the Rust stack is compared with, the Python oracles (docx
# generators, the generators of the Rust tables that read DOC's Python source) and the test-runner image that holds DOC's tests. It is a pinned
# commit of this repository's own history (the last one that has it), read with git archive: nothing of it is in the tree, and it is gitignored.
#
#   bash ci/fetch-python-platform.sh                  # into ./python-platform (from the repository root or anywhere in the checkout)
#   PYTHON_PLATFORM_REF=<commit> bash ci/fetch-python-platform.sh <dir>
#
# Why this commit and not the tag of upstream's doc-dev.walink.org tip: the Python backend and DOC's tests on this branch were changed together
# (features removed from both stacks, the tests that go with them), and the comparisons run those tests on both stacks; upstream's tip still has the removed features.
# After it is extracted, the files the Rust stack also reads or runs (the HTML templates, the STET and Passages data, the pinned requirements, and DOC's tests/)
# are copied over from this tree, so the Python stack always runs on the same data and the same tests as the Rust one.
set -euo pipefail

PYTHON_PLATFORM_REF="${PYTHON_PLATFORM_REF:-c28a79bcb985c9d12d3837744f4a00f9ef0562ab}"
root="$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)"
dest="${1:-$root/python-platform}"

if ! git -C "$root" cat-file -e "$PYTHON_PLATFORM_REF^{commit}" 2>/dev/null; then
  # a shallow or fresh clone: fetch just that commit (GitHub serves any commit reachable from a branch or tag)
  remote="$(git -C "$root" remote | grep -x origin || git -C "$root" remote | head -1)"
  git -C "$root" fetch --no-tags --depth=1 "$remote" "$PYTHON_PLATFORM_REF"
fi

rm -rf "$dest"
mkdir -p "$dest"
# every top-level entry of that commit except the Rust platform, the workflows, the frontend (built from this tree) and the documents
entries=()
while IFS= read -r e; do
  case "$e" in platform-rs|.github|docs|frontend|pdf_proof|working) continue ;; esac
  entries+=("$e")
done < <(git -C "$root" ls-tree --name-only "$PYTHON_PLATFORM_REF")
git -C "$root" archive "$PYTHON_PLATFORM_REF" -- "${entries[@]}" | tar -x -C "$dest"

# the same data, templates and tests as the Rust platform's tree (data/ here is backend/ in the old Python layout)
for d in backend/templates backend/stet/data backend/passages/data; do
  rm -rf "${dest:?}/$d"
done
tar -C "$root" -c --exclude=__pycache__ --exclude=.pytest_cache \
  --transform='s,^data/templates,backend/templates,' \
  --transform='s,^data/stet,backend/stet/data,' \
  --transform='s,^data/passages,backend/passages/data,' \
  --transform='s,^requirements-doc-pins\.txt$,backend/requirements.txt,' \
  data/templates data/stet data/passages requirements-doc-pins.txt tests | tar -x -C "$dest"
echo "python-platform: $(git -C "$root" rev-parse --short=8 "$PYTHON_PLATFORM_REF") in $dest"
