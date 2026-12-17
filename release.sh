#!/bin/sh
set -eu
cd "$(dirname "$0")"

fail() {
    echo "release: $*" >&2
    exit 1
}

[ $# -eq 2 ] || fail "usage: ./release.sh <version> <notes-file>"
version=$1
notes=$2
tag="v$version"
echo "$version" | grep -Eq '^[0-9]+\.[0-9]+(\.[0-9]+)?$' || fail "version must look like 1.5 or 1.5.1"
[ -s "$notes" ] || fail "release notes file $notes is missing or empty"
[ "$(git branch --show-current)" = main ] || fail "switch to main first"
gh auth status >/dev/null 2>&1 || fail "sign in to GitHub with gh auth login"
git fetch --quiet --tags origin main
git merge-base --is-ancestor origin/main HEAD || fail "main is behind origin/main. Pull first."
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    fail "tag $tag already exists"
fi
versioned="Info.plist Cargo.toml Cargo.lock README.md AGENTS.md"
[ -z "$(git status --porcelain -- $versioned)" ] || fail "commit or stash changes to $versioned first"

current=$(plutil -extract CFBundleShortVersionString raw Info.plist)
if [ "$current" != "$version" ]; then
    build=$(plutil -extract CFBundleVersion raw Info.plist)
    plutil -replace CFBundleShortVersionString -string "$version" Info.plist
    plutil -replace CFBundleVersion -string "$((build + 1))" Info.plist
    case $version in
        *.*.*) crate=$version ;;
        *) crate=$version.0 ;;
    esac
    sed -i '' "s/^version = \".*\"/version = \"$crate\"/" Cargo.toml
    cargo update --workspace --offline --quiet
    old=$(echo "$current" | sed 's/\./\\./g')
    sed -i '' -e "s|build/$old/|build/$version/|g" -e "s|^# Mic Lift $old\$|# Mic Lift $version|" README.md AGENTS.md
    git commit --quiet -m "Release $version" -- $versioned
    echo "Committed version $version"
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git archive HEAD | tar -x -C "$work"
mkdir -p build/release-target
ln -s "$PWD/build/release-target" "$work/target"
(cd "$work" && ./build.sh)

mkdir -p build/releases
archive="build/releases/Mic-Lift-$version.zip"
rm -f "$archive"
ditto -c -k --sequesterRsrc --keepParent "$work/build/$version/Mic Lift.app" "$archive"

git tag -a "$tag" -m "Mic Lift $version"
git push --quiet origin main "$tag"
gh release create "$tag" "$archive" --title "Mic Lift $version" --notes-file "$notes" --verify-tag ||
    fail "$tag is pushed but the release wasn't created. Finish with: gh release create $tag $archive --title \"Mic Lift $version\" --notes-file $notes --verify-tag"
echo "Released $(gh release view "$tag" --json url --jq .url)"
