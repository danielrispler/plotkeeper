#!/bin/sh
# Publishes the two Windows packages for the first time (#1150), by hand: npm trusted publishing cannot create a package.
# Daniel runs it in his own terminal, logged in to npm: sh scripts/npm/publish-first.sh <run-id>
# <run-id> is a dry run of release.yml from `main` on the Release PR's commit, whose smoke jobs tested the tarballs.
# It publishes nothing unless the run passed, the npm login owns `plotkeeper`, both tarballs hold that commit's version
# and both names are free. npm asks for the second factor at each publish. A refusal stops it there.
set -eu
run=${1:?usage: scripts/npm/publish-first.sh <run-id>}
work=$(mktemp -d "${TMPDIR:-/tmp}/publish-first.XXXXXX")
trap 'rm -rf "$work"' EXIT
fail() {
  echo "publish-first: $*" >&2
  exit 1
}
version_of() {
  node -p 'JSON.parse(require("fs").readFileSync(0, "utf8")).version'
}

user=$(npm whoami) || fail "log in to npm first: npm login"
npm owner ls plotkeeper | grep -q "^$user " || fail "$user is not an owner of plotkeeper on npm"

repo=danielrispler/plotkeeper
tab=$(printf '\t')
found=$(gh run view "$run" --repo "$repo" --json workflowName,headBranch,headSha,conclusion \
  --jq '[.workflowName, .headBranch, .headSha, .conclusion] | join("\t")')
sha=$(echo "$found" | cut -f 3)
[ "$found" = "npm package${tab}main$tab$sha${tab}success" ] \
  || fail "run $run is not a successful run of the npm package workflow on main: $found"
version=$(gh api "repos/$repo/contents/npm/package.json?ref=$sha" -H "Accept: application/vnd.github.raw+json" | version_of)

gh run download "$run" --repo "$repo" --pattern 'npm-win32-*' --dir "$work"
for platform in win32-x64 win32-arm64; do
  name=@danielrispler/plotkeeper-$platform
  tarball=$work/npm-$platform/danielrispler-plotkeeper-$platform-$version.tgz
  [ -f "$tarball" ] || fail "run $run has no ${tarball##*/}"
  packed=$(tar -xOzf "$tarball" package/package.json | version_of)
  [ "$packed" = "$version" ] || fail "${tarball##*/} holds version $packed"
  if view=$(npm view "$name" version 2>&1); then fail "$name is already on npm: $view"; fi
  case "$view" in
    *E404*) ;;
    *) fail "npm cannot say whether $name is free: $view" ;;
  esac
done

printf 'Publish @danielrispler/plotkeeper-win32-x64 and @danielrispler/plotkeeper-win32-arm64 %s, built from %s, to npm as %s? [y/N] ' "$version" "$sha" "$user"
read -r answer || answer=
[ "$answer" = y ] || fail "nothing published"
for platform in win32-x64 win32-arm64; do
  npm publish "$work/npm-$platform/danielrispler-plotkeeper-$platform-$version.tgz" --access public
done
echo "Now add the trusted publisher to each on npmjs.com (GitHub Actions, $repo, release.yml), then start the publish."
