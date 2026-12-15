#!/usr/bin/env bash
# `docker compose` for a local build, with the footer's version baked in as the real commit.
#
#     scripts/local-compose.sh build          # the same arguments as `docker compose`
#     scripts/local-compose.sh up --build
#
# A plain `docker compose build` bakes the placeholder `rs-build` into the three frontend images (docker-compose.yml: PUBLIC_DOC_VERSION_ARG defaults to it), so the page
# footer says "System version: rs-build". This wrapper sets the two host variables compose reads at build time and then runs `docker compose "$@"`:
#
#   PUBLIC_DOC_VERSION          the 8-character commit (`git rev-parse --short=8 HEAD`, the form the publish workflow bakes), with `-dirty` added when a tracked file
#                               differs from that commit (staged or not). Untracked files do not count: they are not in the commit and the build does not need them to differ.
#   PUBLIC_DOC_BUILD_TIMESTAMP  today's date as MM-DD-YYYY in New York time, as the publish workflow's `TZ=America/New_York date +%m-%d-%Y`
#
# A value already set in the caller's environment is kept. Without git, or outside a git checkout (an unpacked archive), the version is `rs-build` as before, with one
# line on stderr. Plain `bash` 3.2 and POSIX `date`/`git`, so it runs on macOS and on Linux. The git checkout inspected is the one this script lives in.
set -eu

here=${BASH_SOURCE[0]%/*}
[ "$here" != "${BASH_SOURCE[0]}" ] || here=.

if [ -z "${PUBLIC_DOC_VERSION:-}" ]; then
  version=
  if command -v git >/dev/null 2>&1 && commit=$(git -C "$here" rev-parse --short=8 HEAD 2>/dev/null) && [ -n "$commit" ]; then
    version=$commit
    # tracked changes only (-uno); a failing `git status` leaves the commit alone rather than guessing
    if changes=$(git -C "$here" status --porcelain --untracked-files=no 2>/dev/null) && [ -n "$changes" ]; then
      version=$commit-dirty
    fi
  fi
  if [ -z "$version" ]; then
    echo "local-compose.sh: no git or not a git checkout here, so the footer version is rs-build" >&2
    version=rs-build
  fi
  export PUBLIC_DOC_VERSION=$version
fi

if [ -z "${PUBLIC_DOC_BUILD_TIMESTAMP:-}" ]; then
  PUBLIC_DOC_BUILD_TIMESTAMP=$(TZ='America/New_York' date +"%m-%d-%Y")
  export PUBLIC_DOC_BUILD_TIMESTAMP
fi

exec docker compose "$@"
