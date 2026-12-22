#!/bin/sh
# Checks that a tag may make a release: packaging/release-check.sh <tag> <version> <main>
# The tag must be v and the version, such as v0.3.0, and its commit must be on the main branch,
# whose name or commit is <main>. Run it in the repository the tag is in.
set -eu

if [ "$#" -ne 3 ]; then
    echo "Use: packaging/release-check.sh <tag> <version> <main>" >&2
    exit 2
fi
tag=$1 version=$2 main=$3

refuse() {
    echo "No release for $tag: $1" >&2
    exit 1
}

case $tag in
v*) ;;
*) refuse "a release tag starts with v, such as v$version." ;;
esac
number=${tag#v}
echo "$number" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+' ||
    refuse "a release tag is v and three numbers, such as v1.2.3."
[ "$number" = "$version" ] ||
    refuse "the workspace's version is $version. Change it in Cargo.toml on dev first, or tag v$version."
commit=$(git rev-parse --verify --quiet "$tag^{commit}") || refuse "there's no such tag here."
git merge-base --is-ancestor "$commit" "$main" ||
    refuse "its commit isn't on main. Merge dev into main, then tag main."
echo "$tag can make a release."
