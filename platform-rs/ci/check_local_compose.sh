#!/usr/bin/env bash
# Checks scripts/local-compose.sh against a stand-in `docker` that prints what it was given (no Docker needed), in throwaway git repositories:
# clean tree, modified tracked file, untracked file only, values set by the caller, no git, not a checkout, arguments and exit status passed on.
#
#     bash ci/check_local_compose.sh
set -eu

script=$(cd "$(dirname "$0")/../scripts" && pwd)/local-compose.sh
[ -f "$script" ] || { echo "no $script" >&2; exit 1; }
bash_bin=$(command -v bash)
real_git=$(command -v git)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/local-compose.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

stubs=$tmp/stubs
mkdir "$stubs"
cat > "$stubs/docker" <<'STUB'
#!/bin/sh
for a in "$@"; do printf 'ARG[%s]\n' "$a"; done
printf 'VERSION=%s\n' "${PUBLIC_DOC_VERSION-unset}"
printf 'TIMESTAMP=%s\n' "${PUBLIC_DOC_BUILD_TIMESTAMP-unset}"
exit "${STUB_EXIT:-0}"
STUB
chmod +x "$stubs/docker"

# a PATH with the stand-in docker and the basics, but no git
nogit=$tmp/nogit
mkdir "$nogit"
for t in date dirname env sh cat; do ln -s "$(command -v "$t")" "$nogit/$t"; done
ln -s "$stubs/docker" "$nogit/docker"

repo=$tmp/repo
mkdir -p "$repo/platform-rs/scripts"
cp "$script" "$repo/platform-rs/scripts/local-compose.sh"
git_in() { "$real_git" -C "$repo" -c user.name=t -c user.email=t@example.invalid "$@"; }
git_in init -q
echo one > "$repo/tracked.txt"
git_in add -A
git_in commit -q -m first
want=$(git_in rev-parse --short=8 HEAD)
copy=$repo/platform-rs/scripts/local-compose.sh

fail=0
check() { # name, condition result (0 ok)
  if [ "$2" -eq 0 ]; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}
has() { printf '%s\n' "$out" | grep -qxF -- "$1"; }

run() { out=$(env -u PUBLIC_DOC_VERSION -u PUBLIC_DOC_BUILD_TIMESTAMP PATH="$stubs:$PATH" "$@" 2>"$tmp/err") || true; }

run "$bash_bin" "$copy" build
has "VERSION=$want"; check "clean tree: the 8-character commit ($want)" $?
printf '%s\n' "$out" | grep -qE '^TIMESTAMP=[0-9]{2}-[0-9]{2}-[0-9]{4}$'; check "build date is MM-DD-YYYY" $?
has "ARG[compose]" && has "ARG[build]"; check "arguments passed to docker compose" $?
[ ! -s "$tmp/err" ]; check "clean tree: nothing on stderr" $?

echo two > "$repo/tracked.txt"
run "$bash_bin" "$copy" up --build
has "VERSION=$want-dirty"; check "modified tracked file: commit-dirty" $?
has "ARG[up]" && has "ARG[--build]"; check "up --build arguments passed on" $?
git_in add tracked.txt
run "$bash_bin" "$copy" build
has "VERSION=$want-dirty"; check "staged change: commit-dirty" $?
git_in checkout -q HEAD -- tracked.txt

echo new > "$repo/untracked.txt"
run "$bash_bin" "$copy" build
has "VERSION=$want"; check "untracked file only: not dirty" $?
rm "$repo/untracked.txt"

out=$(env PUBLIC_DOC_VERSION=mine PUBLIC_DOC_BUILD_TIMESTAMP=01-02-2003 PATH="$stubs:$PATH" "$bash_bin" "$copy" build)
has "VERSION=mine" && has "TIMESTAMP=01-02-2003"; check "values set by the caller are kept" $?

out=$(env -u PUBLIC_DOC_VERSION PUBLIC_DOC_BUILD_TIMESTAMP=01-02-2003 PATH="$stubs:$PATH" "$bash_bin" "$copy" build)
has "VERSION=$want" && has "TIMESTAMP=01-02-2003"; check "only the date set by the caller: the version is still the commit" $?

run "$bash_bin" "$copy" -f "a file.yml" run --rm "x y"
has "ARG[a file.yml]" && has "ARG[x y]"; check "arguments with spaces arrive whole" $?

rc=0; env STUB_EXIT=7 PATH="$stubs:$PATH" "$bash_bin" "$copy" build >/dev/null || rc=$?
[ "$rc" -eq 7 ]; check "docker's exit status is the script's" $?

# no git on PATH
out=$(env -u PUBLIC_DOC_VERSION -u PUBLIC_DOC_BUILD_TIMESTAMP PATH="$nogit" "$bash_bin" "$copy" build 2>"$tmp/err")
has "VERSION=rs-build"; check "no git: rs-build" $?
[ "$(wc -l < "$tmp/err" | tr -d ' ')" -eq 1 ]; check "no git: one line on stderr" $?
printf '%s\n' "$out" | grep -qE '^TIMESTAMP=[0-9]{2}-[0-9]{2}-[0-9]{4}$'; check "no git: the date is still set" $?

# not a git checkout: the script alone in a plain directory
plain=$tmp/plain/scripts
mkdir -p "$plain"
cp "$script" "$plain/local-compose.sh"
run env GIT_CEILING_DIRECTORIES="$tmp" "$bash_bin" "$plain/local-compose.sh" build
has "VERSION=rs-build"; check "not a git checkout: rs-build" $?
[ "$(wc -l < "$tmp/err" | tr -d ' ')" -eq 1 ]; check "not a git checkout: one line on stderr" $?

# a repository with no commit yet
empty=$tmp/empty/scripts
mkdir -p "$empty"
cp "$script" "$empty/local-compose.sh"
"$real_git" -C "$tmp/empty" init -q
run "$bash_bin" "$empty/local-compose.sh" build
has "VERSION=rs-build"; check "repository without a commit: rs-build" $?

exit "$fail"
