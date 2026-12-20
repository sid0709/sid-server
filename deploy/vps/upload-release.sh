#!/usr/bin/env bash
# Puts a built Sid release on helpmesid.com/downloads/, where the site's Download button and the app's own
# updater both read it. Run on the machine that built it (never needs root):
#
#   deploy/vps/upload-release.sh <dist folder of the release> <version>
#   deploy/vps/upload-release.sh ~/sid/target/dist/1.153.0 1.153.0
#
# The order matters: the files go up under a temporary name, are checked against SHA256SUMS on the server
# and renamed, and latest.json goes LAST, because it is what tells running Sids that a new version exists:
# they must find every file it points at. The host comes from .env (VPS_IP) and is never printed; the login
# is the administrator's key (SID_VPS_USER, default acorn). SID_UNNOTARIZED=1 marks the release as not
# notarized in latest.json.
set -euo pipefail

dist=${1:?usage: upload-release.sh <dist folder> <version>}
version=${2:?usage: upload-release.sh <dist folder> <version>}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "version must look like 1.2.3" >&2; exit 2; }

here=$(cd "$(dirname "$0")" && pwd)
env_file="$here/../../.env"
host=$(awk -F' *= *' '$1=="VPS_IP"{gsub(/["'\'' \r]/,"",$2); print $2}' "$env_file")
[[ -n $host ]] || { echo "VPS_IP is not in $env_file" >&2; exit 2; }
login="${SID_VPS_USER:-acorn}@$host"
remote=/var/www/helpmesid.com/downloads
files=(SID-macos-arm64.zip SID-macos-arm64.dmg)

for name in "${files[@]}" SHA256SUMS SHA256SUMS.sig; do
  [[ -f $dist/$name ]] || { echo "$dist/$name is missing" >&2; exit 2; }
done
(cd "$dist" && shasum -a 256 -c SHA256SUMS)

socket=$(mktemp -u /tmp/sidup.XXXXXX)
opts=(-i "$HOME/.ssh/id_ed25519" -o IdentitiesOnly=yes -o BatchMode=yes -o ControlMaster=auto
  -o "ControlPath=$socket" -o ControlPersist=5m)
trap 'ssh "${opts[@]}" -O exit "$login" 2>/dev/null || true' EXIT

for name in "${files[@]}"; do
  expected=$(awk -v n="$name" '$2==n || $2=="*" n {print $1}' "$dist/SHA256SUMS")
  [[ -n $expected ]] || { echo "SHA256SUMS has no line for $name" >&2; exit 2; }
  scp "${opts[@]}" "$dist/$name" "$login:$remote/$name.part"
  # shellcheck disable=SC2029  # the values are meant to expand here, on this machine
  ssh "${opts[@]}" "$login" \
    "cd $remote && [ \"\$(sha256sum '$name.part' | cut -d' ' -f1)\" = '$expected' ] && mv '$name.part' '$name'" \
    || { echo "$name did not arrive intact; nothing was published" >&2; exit 1; }
done
scp "${opts[@]}" "$dist/SHA256SUMS" "$dist/SHA256SUMS.sig" "$login:$remote/"

dmg=$dist/SID-macos-arm64.dmg
size=$(wc -c <"$dmg" | tr -d ' ')
sha=$(awk '$2=="SID-macos-arm64.dmg" || $2=="*SID-macos-arm64.dmg" {print $1}' "$dist/SHA256SUMS")
notarized=true
if [[ ${SID_UNNOTARIZED:-} == 1 ]]; then notarized=false; fi
latest=$(mktemp)
printf '{\n  "version": "%s",\n  "file": "SID-macos-arm64.dmg",\n  "size": %s,\n  "sha256": "%s",\n  "date": "%s",\n  "notarized": %s\n}\n' \
  "$version" "$size" "$sha" "$(date -u +%F)" "$notarized" >"$latest"
scp "${opts[@]}" "$latest" "$login:$remote/latest.json"
# shellcheck disable=SC2029
ssh "${opts[@]}" "$login" "chmod 644 $remote/*"
rm -f "$latest"
echo "Sid $version is on helpmesid.com/downloads/."
