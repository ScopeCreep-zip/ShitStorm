#!/usr/bin/env bash
# Create the release signing key pair (docs/09 "Sign a release") and store
# the secret half as NIX_SIGNING_KEY in the repository's `release`
# environment (docs/09 sets it up). The secret is never printed and never
# passed in argv or the environment: Nix writes it into a private temporary
# directory, `gh secret set` reads it from there on stdin, and one backup
# copy is kept, readable by its owner only. Only the public key is printed;
# pin it in `services.station.releasePublicKeys`.
#
# usage: tools/make-release-key.sh [KEY_NAME] [BACKUP_DIR]
#   KEY_NAME    default station-release-1
#   BACKUP_DIR  default ~/station-release-key (created mode 0700)
set -euo pipefail

name=${1:-station-release-1}
backup_dir=${2:-$HOME/station-release-key}
repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner)

case $name in
  *[!a-zA-Z0-9._-]* | "") echo "key name may hold only letters, digits, . _ -" >&2; exit 2 ;;
esac
for tool in docker gh; do
  command -v "$tool" >/dev/null || { echo "$tool is required" >&2; exit 2; }
done
if [ -e "$backup_dir/$name.sec" ]; then
  echo "$backup_dir/$name.sec exists; choose another key name to rotate" >&2
  exit 1
fi

umask 077
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

docker run --rm -v "$work:/k" nixos/nix sh -c '
  umask 077
  nix --extra-experimental-features nix-command key generate-secret --key-name "$1" > /k/key.sec
  nix --extra-experimental-features nix-command key convert-secret-to-public < /k/key.sec > /k/key.pub
' sh "$name" >/dev/null

[ -s "$work/key.sec" ] && [ -s "$work/key.pub" ] || { echo "key generation failed" >&2; exit 1; }

gh secret set NIX_SIGNING_KEY --env release --repo "$repo" < "$work/key.sec" >/dev/null

mkdir -p "$backup_dir"
chmod 700 "$backup_dir"
cp "$work/key.sec" "$backup_dir/$name.sec"
chmod 600 "$backup_dir/$name.sec"
cp "$work/key.pub" "$backup_dir/$name.pub"

echo "NIX_SIGNING_KEY set in the release environment of $repo; secret backup at $backup_dir/$name.sec (move it to offline storage)" >&2
cat "$work/key.pub"
