#!/bin/sh
# Checks release-check.sh against a small repository of its own: packaging/test-release.sh
set -eu

check=$(cd "$(dirname "$0")" && pwd)/release-check.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
    echo "release-check.sh is wrong: $1" >&2
    exit 1
}

# main has one commit, tagged v1.2.3, and a side branch has one more, tagged v1.2.4.
cd "$work"
git init --quiet --initial-branch=main
commit() { git -c user.name=test -c user.email=test@example.com commit --quiet --allow-empty -m "$1"; }
commit first
git tag v1.2.3
git tag 1.2.3
git tag v1.2
git checkout --quiet -b side
commit second
git tag v1.2.4

allowed() {
    "$check" "$@" main > "$work/said" 2>&1 || fail "it refused $1 for $2: $(cat "$work/said")"
}
refused() {
    wanted=$1
    shift
    if "$check" "$@" main > "$work/said" 2>&1; then
        fail "it allowed $1 for $2"
    fi
    grep -qF "$wanted" "$work/said" || fail "for $1 it said \"$(cat "$work/said")\", not \"$wanted\""
}

allowed v1.2.3 1.2.3
refused "the workspace's version is 1.3.0" v1.2.3 1.3.0
refused "starts with v" 1.2.3 1.2.3
refused "three numbers" v1.2 1.2
refused "three numbers" v1.2.3-rc1 1.2.3-rc1
refused "no such tag" v9.9.9 9.9.9
refused "isn't on main" v1.2.4 1.2.4
if "$check" v1.2.3 1.2.3 > /dev/null 2>&1; then
    fail "it ran without the main branch"
fi
echo "release-check.sh is right."
