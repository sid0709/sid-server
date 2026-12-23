#!/usr/bin/env bash
# Publishes a release of Sid for the Mac that sid's packaging/release-mac.sh built and copied here, and puts its
# changelog on the website. release-mac.sh runs it; by hand it is the same (docs/deploy-vps.md, "Mac releases"):
#
#   deploy/release/publish-mac.sh <version>                   the whole publish
#   deploy/release/publish-mac.sh <version> --changelog-only  only the changelog (a corrected word): no tag, no upload
#   deploy/release/publish-mac.sh <version> --check           the checks that need no files (add --changelog-only to
#                                                             leave out the VPS); nothing changes
#
# mac-releases/<version>/ (git-ignored) holds what release-mac.sh copied: changelog.json, the published form with each
# release's date, and for a release SID-macos-arm64.dmg, SID-macos-arm64.zip, SHA256SUMS and SHA256SUMS.sig, plus the
# SID-windows-* files when the release has them (release-mac.sh --windows; SHA256SUMS lists them). A step that an
# earlier run finished is skipped, so after a failure run it again. The steps:
#   1. Checks: on main, no changed or new files, not behind origin/main and ahead of it only by release commits of
#      web/content/changelog.json; the VPS takes the upload (upload-release.sh --check); the files are there and match
#      SHA256SUMS; the changelog is well formed and its newest release is <version> (check_changelog.py).
#   2. web/content/changelog.json becomes the new changelog, committed alone.
#   3. The tag mac-v<version> on that commit, never moved or made twice. (sid-server's own version is the one in its
#      Cargo.toml; these tags mark the Sid releases it published.)
#   4. The upload to helpmesid.com/downloads/: deploy/vps/upload-release.sh, latest.json last.
#   5. git push of main and the tag. deploy-site.yml then builds the site with the new changelog and puts it on the VPS.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
files="SID-macos-arm64.dmg SID-macos-arm64.zip SHA256SUMS SHA256SUMS.sig"
published=web/content/changelog.json

usage() { echo "usage: deploy/release/publish-mac.sh <version> [--check] [--changelog-only]" >&2; exit 2; }
version=${1:-}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || usage
shift
check=0
changelog=0
for flag in "$@"; do
  case $flag in
    --check) check=1 ;;
    --changelog-only) changelog=1 ;;
    *) usage ;;
  esac
done

step() { printf '\n== sid-server: %s\n' "$*"; }
say() { printf '   %s\n' "$*"; }
indent() { sed 's/^/   /'; }
die() { printf '\npublish-mac: %s\n' "$*" >&2; exit 1; }

cd "$root"
stage=$root/mac-releases/$version
tag=mac-v$version

# ---- 1. Checks ------------------------------------------------------------------------------------------------------

step "1. Checks: Sid $version$([[ $changelog == 1 ]] && echo ', the changelog only' || true)"
command -v python3 >/dev/null || die "python3 is missing"
branch=$(git branch --show-current)
[[ $branch == main ]] || die "sid-server is on ${branch:-a detached HEAD}, not main: switch it to main first"
changes=$(git status --porcelain | grep -v -E '^.. (.*/)?\.DS_Store$' || true)
[[ -z $changes ]] || die "sid-server has changed or new files; commit them through a pull request, or remove them:"$'\n'"$changes"
git fetch --quiet --tags origin main || die "git fetch origin main failed"
behind=$(git rev-list --count HEAD..origin/main)
[[ $behind == 0 ]] || die "main is $behind commit(s) behind origin/main: git pull --rebase first"
for commit in $(git rev-list origin/main..HEAD); do
  [[ $(git diff-tree --no-commit-id --name-only -r "$commit") == "$published" ]] \
    || die "main has an unpushed commit $(git rev-parse --short "$commit") that is not a release of the changelog: it goes to main through a pull request"
done
say "main at $(git rev-parse --short HEAD), clean, not behind origin/main ($(git rev-list --count origin/main..HEAD) unpushed release commit(s))"
if [[ $changelog == 0 ]]; then
  "$root/deploy/vps/upload-release.sh" --check 2>&1 | indent || die "the VPS does not take the upload (above)"
fi
if [[ $check == 1 ]]; then
  say "sid-server is ready to publish"
  exit 0
fi

[[ -f $stage/changelog.json ]] || die "mac-releases/$version/changelog.json is missing: sid's packaging/release-mac.sh puts it there"
if [[ $changelog == 0 ]]; then
  for name in $files; do
    [[ -f $stage/$name ]] || die "mac-releases/$version/$name is missing: sid's packaging/release-mac.sh puts it there"
  done
  (cd "$stage" && shasum -a 256 -c SHA256SUMS >/dev/null) || die "the files in mac-releases/$version do not match their SHA256SUMS"
  say "the release files match their SHA256SUMS"
  # Windows files, when the release has them, are covered above: what is listed is there. One that is there and not
  # listed would be left behind.
  for path in "$stage"/SID-windows-*; do
    [[ -e $path ]] || continue
    name=${path##*/}
    awk -v n="$name" '$2==n || $2=="*" n {found=1} END {exit !found}' "$stage/SHA256SUMS" \
      || die "mac-releases/$version/$name has no line in SHA256SUMS: sid's packaging/release-mac.sh --windows adds it"
    say "with $name"
  done
fi
python3 "$root/deploy/release/check_changelog.py" "$stage/changelog.json" --newest "$version" 2>&1 | indent \
  || die "this changelog cannot go on the website (above)"

# ---- 2. Commit the changelog ----------------------------------------------------------------------------------------

step "2. The changelog: $published"
if cmp -s "$stage/changelog.json" "$published"; then
  say "$published already holds it"
else
  cp "$stage/changelog.json" "$published"
  if [[ $changelog == 1 ]]; then
    message="changelog: correct the published notes of Sid $version"
  else
    message="release: Sid $version for the Mac"
  fi
  git commit --quiet -m "$message" -m "Published by deploy/release/publish-mac.sh from sid's changelog.json." -- "$published"
  say "committed: $message"
fi

# ---- 3. Tag, 4. Upload ----------------------------------------------------------------------------------------------

if [[ $changelog == 0 ]]; then
  step "3. Tag $tag"
  head=$(git rev-parse HEAD)
  if tagged=$(git rev-parse -q --verify "refs/tags/$tag^{commit}"); then
    if [[ $tagged != "$head" ]]; then
      if [[ -z $(git ls-remote --tags origin "refs/tags/$tag") ]]; then
        die "$tag marks $(git rev-parse --short "$tagged"), not HEAD, and was never pushed: remove it (git tag -d $tag) and run again"
      fi
      die "$tag already marks $(git rev-parse --short "$tagged") on origin, not HEAD. A tag is never moved or made twice: release a new version."
    fi
    say "$tag is already on HEAD: kept"
  else
    git tag -a "$tag" -m "Sid $version for the Mac"
    say "tagged $(git rev-parse --short HEAD) as $tag"
  fi

  step "4. Upload to helpmesid.com/downloads/"
  "$root/deploy/vps/upload-release.sh" "$stage" "$version" 2>&1 | indent || die "the upload stopped (above); run the release again to retry"
fi

# ---- 5. Push --------------------------------------------------------------------------------------------------------

step "5. Push"
if [[ -n $(git rev-list origin/main..HEAD) ]]; then
  git push --quiet origin main || die "git push of main failed: if origin/main moved, git pull --rebase and run again"
  say "pushed main: deploy-site.yml now builds the site with the new changelog and puts it on the VPS"
else
  say "origin/main already has the changelog"
fi
if [[ $changelog == 0 ]]; then
  git push --quiet origin "refs/tags/$tag" || die "git push of $tag failed; run again"
  say "pushed $tag"
fi
rm -rf -- "${stage:?}"
say "done; mac-releases/$version is removed"
