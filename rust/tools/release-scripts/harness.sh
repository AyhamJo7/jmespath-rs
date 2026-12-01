#!/bin/sh
# Run a release script in the case folder as in a jmespath.py checkout on `develop`: the folder is
# the work tree of a fresh repository kept outside it (so `.git` is not a written file), with a
# fixed author and dates, so commits get the same hashes in every run.
# Usage: harness.sh py|<dir of Rust binaries> <program> [args...]
# Case environment: START_BRANCH=<branch> to start elsewhere, DIRTY=1 for a pending change,
# NO_SUBMODULE=1 to remove jmespath.test before the run.
set -e
mode=$1
prog=$2
shift 2
GIT_DIR=$(mktemp -d)/repo.git
GNUPGHOME=$(mktemp -d)
export GIT_DIR GNUPGHOME
export GIT_WORK_TREE="$PWD" GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=Release GIT_AUTHOR_EMAIL=release@example.invalid
export GIT_COMMITTER_NAME=Release GIT_COMMITTER_EMAIL=release@example.invalid
export GIT_AUTHOR_DATE=2026-01-01T00:00:00Z GIT_COMMITTER_DATE=2026-01-01T00:00:00Z
git init -q -b develop
git add -A
git commit -q -m init
git branch master
if [ -n "$START_BRANCH" ]; then git checkout -q "$START_BRANCH"; fi
if [ -n "$DIRTY" ]; then echo "# pending" >> setup.py; fi
if [ -n "$NO_SUBMODULE" ]; then rm -rf jmespath.test; fi
set +e
if [ "$mode" = py ]; then
    exec python3 "scripts/$prog" "$@"
fi
exec "$mode/$prog" "$@"
